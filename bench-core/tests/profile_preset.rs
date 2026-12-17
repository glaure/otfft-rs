//! UI-2 and UI-4: the Profile preset: every instruction set the CPU can run, and thread counts.

use otfft_bench_core::run::{
    Job, Kind, Options, Preset, Scope, complex_jobs, measure_scoped, run_scoped, thread_counts, thread_rows,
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

#[test]
fn thread_rows_are_checked_and_carry_their_thread_count() {
    let rows = thread_rows(1 << 19, &[2, 3], 0.0005);
    assert_eq!(rows.iter().map(|r| r.threads).collect::<Vec<_>>(), vec![2, 3]);
    assert!(rows.iter().all(|r| r.correct && r.library == "otfft-rs" && r.class.is_none() && r.length == 1 << 19));
    assert!(thread_rows(1 << 18, &[2], 0.0005).is_empty(), "below THREADS_MIN_LEN there is no two-phase plan");
    assert!(thread_rows(3 << 18, &[2], 0.0005).is_empty(), "not a power of two");
}

#[test]
fn a_run_has_thread_rows_only_at_long_powers_of_two_and_keeps_the_pin_setting() {
    let options = Options { sample_seconds: 0.0005, pin_and_raise: true, cpp: None, fftw: None };
    // the jobs are chosen here, as the app would with a custom list: one short, one long
    let jobs = complex_jobs(&[1024, 1 << 19]);
    let scope = Scope { classes: false, all_isas: false, threads: vec![2] };
    let p = run_scoped(Preset::Profile, &scope, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    let threaded: Vec<_> = p.measurements.iter().filter(|m| m.threads > 1).collect();
    assert_eq!(threaded.len(), 1);
    assert!(threaded.iter().all(|m| m.length == 1 << 19 && m.threads == 2 && m.correct));
    assert!(p.settings.pin_and_raise);
    assert!(p.measurements.iter().all(|m| m.correct));
}
