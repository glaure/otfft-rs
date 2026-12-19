//! UI-13: a tuning table from a profile.

use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::profile::{Measurement, Profile, Settings};
use otfft_bench_core::tuning::from_profile;
use otfft_rs::{Isa, Kernel, Tuning};

fn row(isa: &str, n: usize, class: Option<&str>, median: f64) -> Measurement {
    Measurement {
        kind: "complex".into(),
        length: n,
        library: "otfft-rs".into(),
        isa: Some(isa.into()),
        class: class.map(Into::into),
        threads: 1,
        samples_ns: vec![median; 7],
        median_ns: Some(median),
        correct: true,
        noisy: false,
    }
}

fn profile(rows: Vec<Measurement>) -> Profile {
    let settings = Settings {
        preset: "standard".into(),
        kinds: vec!["complex".into()],
        lengths: vec![],
        pin_and_raise: false,
        pinned_cpu: None,
        priority_raised: false,
        power: Default::default(),
        cpp_backend: None,
    };
    Profile::new(MachineInfo::detect(), settings, vec![], rows)
}

fn good_rows() -> Vec<Measurement> {
    let mut v = vec![
        row("avx2", 1024, Some("Dif4"), 1000.0),
        row("avx2", 1024, Some("Dif8"), 900.0),
        row("avx2", 1024, Some("Dit8"), 930.0), // within 5% of Dif8
        row("avx2", 1 << 16, Some("Dif4"), 50_000.0),
        row("avx2", 1 << 16, Some("Dit16"), 40_000.0),
        row("sse2", 1024, Some("Dif4"), 2000.0),
        row("sse2", 1024, Some("Dit4"), 2500.0),
    ];
    // Rows a table is not made of: the default plan, other libraries, threads, real, not a power of two.
    v.push(row("avx2", 1024, None, 1.0));
    let mut other = row("avx2", 1024, Some("Dit16"), 1.0);
    other.library = "rustfft".into();
    v.push(other);
    let mut threaded = row("avx2", 1024, Some("Dit16"), 1.0);
    threaded.threads = 4;
    v.push(threaded);
    let mut real = row("avx2", 1024, Some("Dit16"), 1.0);
    real.kind = "real".into();
    v.push(real);
    v.push(row("avx2", 1000, Some("Dit16"), 1.0));
    v
}

#[test]
fn the_table_has_the_fastest_class_per_instruction_set_and_length() {
    let t = from_profile(&profile(good_rows())).unwrap();
    assert_eq!(t.tuning.len(), 3);
    assert_eq!(t.tuning.kernel(Isa::Avx2, 1024), Some(Kernel::Dif8));
    assert_eq!(t.tuning.kernel(Isa::Avx2, 1 << 16), Some(Kernel::Dit16));
    assert_eq!(t.tuning.kernel(Isa::Sse2, 1024), Some(Kernel::Dif4));
    let text = t.text();
    assert_eq!(Tuning::parse(&text).unwrap(), t.tuning, "the library reads the file back");
    assert!(text.contains(&MachineInfo::detect().cpu_brand), "the CPU is in the comments");
    assert!(text.contains("# avx2 10 Dif8: within 5%: Dit8 +3.3%"), "{text}");
    assert!(!text.contains("avx2 16 Dit16: within"), "Dif4 is 25% slower, not a tie");
}

#[test]
fn wrong_rows_and_noisy_rows_that_could_change_the_winner_are_refused_and_named() {
    let mut rows = good_rows();
    rows[1].noisy = true; // avx2 2^10 Dif8, the fastest
    rows[2].noisy = true; // avx2 2^10 Dit8, within 5% of it
    rows[5].correct = false; // sse2 2^10 Dif4
    rows[5].median_ns = None;
    rows[5].samples_ns.clear();
    let problems = from_profile(&profile(rows)).unwrap_err();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems.iter().any(|p| p.starts_with("complex 2^10 sse2 Dif4: wrong result")), "{problems:?}");
    assert!(problems.iter().any(|p| p.starts_with("complex 2^10 avx2 Dif8: noisy") && p.ends_with("the fastest class")), "{problems:?}");
    assert!(problems.iter().any(|p| p.starts_with("complex 2^10 avx2 Dit8: noisy") && p.ends_with("within 5% of the fastest (Dif8)")), "{problems:?}");
}

#[test]
fn a_noisy_row_too_slow_to_win_is_kept_in_the_comments() {
    let mut rows = good_rows();
    rows[0].noisy = true; // avx2 2^10 Dif4, 11% slower than Dif8
    rows[3].noisy = true; // avx2 2^16 Dif4, 25% slower than Dit16
    let t = from_profile(&profile(rows)).unwrap();
    assert_eq!(t.tuning.kernel(Isa::Avx2, 1024), Some(Kernel::Dif8));
    assert!(t.text().contains("# noisy, but more than 5% slower than the fastest: avx2 10 Dif4, avx2 16 Dif4"), "{}", t.text());
}

#[test]
fn a_profile_without_class_rows_or_with_unknown_names_is_refused() {
    let problems = from_profile(&profile(vec![row("avx2", 1024, None, 1.0)])).unwrap_err();
    assert!(problems[0].contains("no timings of the single classes"), "{problems:?}");
    let problems = from_profile(&profile(vec![row("avx512", 1024, Some("Dif4"), 1.0)])).unwrap_err();
    assert_eq!(problems, ["complex 2^10 avx512 Dif4: unknown instruction set or class"]);
}
