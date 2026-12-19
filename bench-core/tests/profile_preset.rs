//! UI-2 and UI-4: the Profile preset: every instruction set the CPU can run, and thread counts.

use otfft_bench_core::run::{
    Job, Kind, Options, Preset, Scope, complex_jobs, has_thread_rows, measure_scoped, real_thread_rows, run_scoped,
    thread_counts, thread_rows,
};
use otfft_rs::{Isa, isa_name};
use std::sync::atomic::AtomicBool;

fn profile_scope() -> Scope {
    Preset::Profile.scope(8)
}

#[test]
fn the_profile_preset_has_the_jobs_of_standard_and_a_wider_scope() {
    assert_eq!(Preset::Profile.jobs(), Preset::Standard.jobs());
    assert_eq!(Preset::from_name("profile"), Some(Preset::Profile));
    assert_eq!(Preset::Profile.name(), "profile");
    let s = Preset::Profile.scope(8);
    assert!(s.classes && s.all_isas);
    assert_eq!(s.threads, vec![2, 4, 8]);
    let st = Preset::Standard.scope(8);
    assert!(st.classes && !st.all_isas && st.threads.is_empty());
    let q = Preset::Quick.scope(8);
    assert!(!q.classes && !q.all_isas && q.threads.is_empty());
}

#[test]
fn thread_counts_are_powers_of_two_below_the_cpu_count_and_the_count_itself() {
    assert!(thread_counts(0).is_empty() && thread_counts(1).is_empty());
    assert_eq!(thread_counts(2), vec![2]);
    assert_eq!(thread_counts(6), vec![2, 4, 6]);
    assert_eq!(thread_counts(8), vec![2, 4, 8]);
    assert_eq!(thread_counts(12), vec![2, 4, 8, 12]);
}

#[test]
fn every_available_instruction_set_gets_its_default_row_and_every_class() {
    let jobs = [Job { kind: Kind::Complex, length: 256 }, Job { kind: Kind::Real, length: 256 }];
    let rows: Vec<_> = jobs.iter().flat_map(|&j| measure_scoped(j, &profile_scope(), 0.0005, &Default::default())).collect();
    assert!(rows.iter().all(|r| r.correct), "every row is right");
    let detected = isa_name(Isa::detect());
    for isa in Isa::ALL.iter().filter(|i| i.is_available()) {
        let name = isa_name(*isa);
        for kind in ["complex", "real"] {
            let classes = rows.iter().filter(|r| r.kind == kind && r.library == "otfft-rs" && r.isa.as_deref() == Some(name) && r.class.is_some()).count();
            assert_eq!(classes, 6, "{kind} classes on {name}");
        }
        let default_rows = rows.iter().filter(|r| r.kind == "complex" && r.library == "otfft-rs" && r.isa.as_deref() == Some(name) && r.class.is_none()).count();
        assert_eq!(default_rows, 1, "one row of the default class on {name} ({detected} is detected)");
    }
}

#[test]
fn an_instruction_set_that_cannot_plan_a_length_gives_no_row_and_the_others_still_do() {
    // a mixed length has no Avx2Fma plan (D54) and no classes; the rest are still timed
    let rows = measure_scoped(Job { kind: Kind::Complex, length: 60 }, &profile_scope(), 0.0005, &Default::default());
    assert!(rows.iter().all(|r| r.correct && r.class.is_none()));
    for isa in Isa::ALL {
        let n = rows.iter().filter(|r| r.library == "otfft-rs" && r.isa.as_deref() == Some(isa_name(*isa))).count();
        assert!(n <= 1, "{} rows on {}", n, isa_name(*isa));
    }
    assert!(rows.iter().any(|r| r.library == "rustfft"));
}

fn threaded(threads: &[usize]) -> Scope {
    Scope { threads: threads.to_vec(), samples: 3, ..Scope::default() }
}

#[test]
fn thread_rows_are_checked_and_carry_their_thread_count() {
    let rows = thread_rows(1 << 19, &threaded(&[2, 3]), 0.0005, &Default::default());
    assert_eq!(rows.iter().map(|r| r.threads).collect::<Vec<_>>(), vec![2, 3]);
    assert!(rows.iter().all(|r| r.correct && r.library == "otfft-rs" && r.class.is_none() && r.length == 1 << 19));
    assert!(thread_rows(1 << 18, &threaded(&[2]), 0.0005, &Default::default()).is_empty(), "2^18 needs 3 threads (min_threads), so no two-phase plan on 2");
    assert!(thread_rows(1 << 15, &threaded(&[24]), 0.0005, &Default::default()).is_empty(), "below THREADS_MIN_LEN there is no two-phase plan");
    assert!(thread_rows(3 << 18, &threaded(&[2]), 0.0005, &Default::default()).is_empty(), "not a power of two");
}

#[test]
fn with_classes_every_class_is_timed_on_the_threads() {
    let scope = Scope { classes: true, ..threaded(&[2]) };
    let rows = thread_rows(1 << 19, &scope, 0.0005, &Default::default());
    let detected = isa_name(Isa::detect());
    assert!(rows.iter().all(|r| r.correct && r.threads == 2 && r.isa.as_deref() == Some(detected)));
    let mut classes: Vec<_> = rows.iter().filter_map(|r| r.class.clone()).collect();
    classes.sort();
    classes.dedup();
    assert_eq!(classes.len(), 6);
    assert_eq!(rows.len(), 7, "new and the six classes");
}

#[test]
fn with_all_instruction_sets_each_gets_its_default_class_on_the_threads() {
    let scope = Scope { all_isas: true, ..threaded(&[2]) };
    let rows = thread_rows(1 << 19, &scope, 0.0005, &Default::default());
    assert!(rows.iter().all(|r| r.correct && r.threads == 2 && r.class.is_none()));
    let mut got: Vec<_> = rows.iter().map(|r| r.isa.clone().unwrap()).collect();
    let mut want: Vec<_> = Isa::ALL.iter().filter(|i| i.is_available()).map(|&i| isa_name(i).to_string()).collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn a_run_has_thread_rows_only_at_long_powers_of_two_and_keeps_the_pin_setting() {
    let options = Options { sample_seconds: 0.0005, pin_and_raise: true, cpp: None, fftw: None };
    // the jobs are chosen here, as the app would with a custom list: one short, one long
    let jobs = complex_jobs(&[1024, 1 << 19]);
    let scope = Scope { threads: vec![2], ..Scope::default() };
    let p = run_scoped(Preset::Profile, &scope, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    let threaded: Vec<_> = p.measurements.iter().filter(|m| m.threads > 1).collect();
    assert_eq!(threaded.len(), 1);
    assert!(threaded.iter().all(|m| m.length == 1 << 19 && m.threads == 2 && m.correct));
    assert!(p.settings.pin_and_raise);
    assert!(p.measurements.iter().all(|m| m.correct));
}

/// D98, D118: the real transform gets thread rows from `RealFft::THREADS_MIN_LEN` (2^18), where it can run on
/// threads (with enough of them, `RealFft::min_threads`); each row is checked and carries its thread count,
/// with classes on the detected set.
#[test]
fn real_thread_rows_start_at_twice_the_complex_length() {
    let job = |kind, length| Job { kind, length };
    assert!(has_thread_rows(job(Kind::Complex, 1 << 16)));
    assert!(!has_thread_rows(job(Kind::Complex, 1 << 15)));
    assert!(!has_thread_rows(job(Kind::Real, 1 << 17)));
    assert!(has_thread_rows(job(Kind::Real, 1 << 18)));
    assert!(!has_thread_rows(job(Kind::Real, 3 << 19)));
    assert!(real_thread_rows(1 << 19, &threaded(&[2]), 0.0005, &Default::default()).is_empty(), "the half length 2^18 needs 3 threads");

    let rows = real_thread_rows(1 << 20, &Scope { classes: true, ..threaded(&[2, 3]) }, 0.0005, &Default::default());
    let detected = isa_name(Isa::detect());
    assert_eq!(rows.len(), 14, "new and the six classes, for two counts");
    assert!(rows.iter().all(|r| r.correct && r.kind == "real" && r.length == 1 << 20 && r.library == "otfft-rs"));
    assert!(rows.iter().all(|r| r.isa.as_deref() == Some(detected) && (r.threads == 2 || r.threads == 3)));
}

#[test]
fn a_run_has_real_thread_rows_too() {
    let options = Options { sample_seconds: 0.0005, pin_and_raise: true, cpp: None, fftw: None };
    let jobs = vec![Job { kind: Kind::Real, length: 1 << 19 }, Job { kind: Kind::Real, length: 1 << 20 }];
    let scope = Scope { threads: vec![2], samples: 3, ..Scope::default() };
    let p = run_scoped(Preset::Profile, &scope, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    let threaded: Vec<_> = p.measurements.iter().filter(|m| m.threads > 1).collect();
    assert_eq!(threaded.len(), 1);
    assert!(threaded[0].kind == "real" && threaded[0].length == 1 << 20 && threaded[0].correct);
}
