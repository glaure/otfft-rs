//! The tuning table and the `ffttune` tool (README step 8, D47).

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, Scale, Tuning};
use std::process::Command;

fn scratch_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("otfft-rs-{}-{name}", std::process::id()))
}

#[test]
fn a_table_is_read_with_comments_and_blank_lines() {
    let t = Tuning::parse(
        "# first\n\notfft-tuning 1   # header\navx2 17 Dif8\n  sse2 3 Dit16 # tie\nscalar 0 Dif4\navx512 12 Dit8\n",
    )
    .unwrap();
    assert_eq!(t.len(), 4);
    assert_eq!(t.kernel(Isa::Avx512, 1 << 12), Some(Kernel::Dit8));
    assert_eq!(t.kernel(Isa::Avx2, 1 << 12), None, "avx512 is its own set");
    assert_eq!(t.kernel(Isa::Avx2, 1 << 17), Some(Kernel::Dif8));
    assert_eq!(t.kernel(Isa::Sse2, 8), Some(Kernel::Dit16));
    assert_eq!(t.kernel(Isa::Scalar, 1), Some(Kernel::Dif4));
    assert_eq!(t.kernel(Isa::Avx2, 1 << 16), None, "no entry");
    assert_eq!(t.kernel(Isa::Sse2, 1 << 17), None, "other instruction set");
    assert_eq!(t.kernel(Isa::Avx2, 3 << 16), None, "not a power of two");
    assert!(Tuning::parse("otfft-tuning 1\n").unwrap().is_empty());
}

#[test]
fn a_bad_table_is_refused_with_its_line() {
    let cases = [
        ("", 0, "empty"),
        ("# only a comment\n", 0, "no header"),
        ("avx2 17 Dif8\n", 1, "no header"),
        ("otfft-tuning 2\n", 1, "version"),
        ("otfft-tuning 1\navx2 17\n", 2, "too few fields"),
        ("otfft-tuning 1\navx2 17 Dif8 extra\n", 2, "too many fields"),
        ("otfft-tuning 1\n\nneon2 17 Dif8\n", 3, "unknown isa"),
        ("otfft-tuning 1\navx2 17 Dif32\n", 2, "unknown class"),
        ("otfft-tuning 1\navx2 dif Dif8\n", 2, "not a number"),
        ("otfft-tuning 1\navx2 41 Dif8\n", 2, "too long"),
        ("otfft-tuning 1\navx2 -1 Dif8\n", 2, "negative"),
        ("otfft-tuning 1\navx2 5 Dif8\navx2 5 Dif4\n", 3, "twice"),
        ("otfft-tuning 1\ndif4 5 Dif8\n", 2, "isa case"),
    ];
    for (text, line, what) in cases {
        let e = Tuning::parse(text).expect_err(what);
        assert_eq!(e.line, line, "{what}: {e}");
        assert!(!e.message.is_empty());
    }
    let e = Tuning::load(scratch_file("missing")).unwrap_err();
    assert_eq!(e.line, 0);
}

#[test]
fn text_and_table_round_trip() {
    let mut t = Tuning::new();
    t.set(Isa::Avx2, 12, Kernel::Dit8);
    t.set(Isa::Scalar, 3, Kernel::Dif16);
    t.set(Isa::Avx2, 4, Kernel::Dif4);
    t.set(Isa::Avx2, 12, Kernel::Dif8); // replaces
    assert_eq!(t.len(), 3);
    let text = t.to_text(&["from a test".to_string()]);
    assert_eq!(text, "otfft-tuning 1\n# from a test\nscalar 3 Dif16\navx2 4 Dif4\navx2 12 Dif8\n");
    assert_eq!(Tuning::parse(&text).unwrap(), t);
    let path = scratch_file("roundtrip.txt");
    std::fs::write(&path, &text).unwrap();
    assert_eq!(Tuning::load(&path).unwrap(), t);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn with_tuning_uses_the_class_of_the_table_and_the_default_elsewhere() {
    let isa = Isa::detect();
    let mut t = Tuning::new();
    t.set(isa, 6, Kernel::Dit16);
    t.set(isa, 7, Kernel::Dif16);
    let plan = ComplexFft::with_tuning(64, &t).unwrap();
    assert_eq!((plan.kernel(), plan.isa()), (Some(Kernel::Dit16), isa));
    assert_eq!(ComplexFft::with_tuning(128, &t).unwrap().kernel(), Some(Kernel::Dif16));
    assert_eq!(ComplexFft::with_tuning(256, &t).unwrap().kernel(), Some(Kernel::default_for_isa(256, isa)));
    assert_eq!(ComplexFft::with_tuning(12, &t).unwrap().kernel(), None, "mixed radix has no class");
    assert!(ComplexFft::with_tuning(0, &t).is_err());

    // a tuned plan gives the transform of the direct sum
    let x: Vec<Complex> = (0..64).map(|i| Complex::new((i as f64).sin(), 0.5 * i as f64)).collect();
    let mut y = x.clone();
    let mut scratch = vec![Complex::default(); 64];
    plan.process(&mut y, &mut scratch, Direction::Forward, Scale::None).unwrap();
    for (k, got) in y.iter().enumerate() {
        let mut want = Complex::default();
        for (j, v) in x.iter().enumerate() {
            want = want + *v * Complex::expj(-2.0 * std::f64::consts::PI * ((j * k) % 64) as f64 / 64.0);
        }
        assert!((*got - want).abs() < 1e-9 * 64.0, "bin {k}");
    }
}

/// TUN-4, D130: an `avx2fma` entry is used where the CPU has AVX2 and FMA and the table has no entry of the
/// detected set for the length; an entry of the detected set comes first; without FMA the entry is ignored.
/// D155: on a CPU where `detect` gives `Avx512`, a length without an `avx512` entry takes the class of its
/// `avx2` entry, on `Avx512`; an `avx512` entry wins over it. Elsewhere `avx512` entries are not used.
#[test]
fn with_tuning_on_avx512_falls_back_to_the_avx2_entry() {
    let isa = Isa::detect();
    let mut t = Tuning::new();
    t.set(Isa::Avx2, 10, Kernel::Dit8);
    t.set(Isa::Avx2, 11, Kernel::Dit4);
    t.set(Isa::Avx512, 11, Kernel::Dif16);
    let at = |n: usize| {
        let plan = ComplexFft::with_tuning(n, &t).unwrap();
        (plan.kernel().unwrap(), plan.isa())
    };
    match isa {
        Isa::Avx512 => {
            assert_eq!(at(1 << 10), (Kernel::Dit8, Isa::Avx512), "the avx2 entry");
            assert_eq!(at(1 << 11), (Kernel::Dif16, Isa::Avx512), "the avx512 entry wins");
        }
        Isa::Avx2 => {
            assert_eq!(at(1 << 10), (Kernel::Dit8, Isa::Avx2));
            assert_eq!(at(1 << 11), (Kernel::Dit4, Isa::Avx2), "an avx512 entry is not used");
        }
        _ => assert_eq!(at(1 << 10), (Kernel::default_for_isa(1 << 10, isa), isa)),
    }
    let n = 1 << 10;
    let plan = ComplexFft::with_tuning(n, &t).unwrap();
    let x: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.7).cos(), (i as f64 * 0.3).sin())).collect();
    let mut y = x.clone();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut y, &mut scratch, Direction::Forward, Scale::None).unwrap();
    for k in [0, 1, 77, n - 1] {
        let want = x.iter().enumerate().fold(Complex::default(), |acc, (j, &v)| {
            acc + v * Complex::expj(-2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64)
        });
        assert!((y[k] - want).abs() < 1e-9 * n as f64, "k={k}");
    }
}

/// The plan of an `avx2fma` entry gives the direct sum in both directions.
#[test]
fn with_tuning_uses_an_avx2fma_entry_where_the_cpu_has_fma() {
    let isa = Isa::detect();
    let fma = Isa::Avx2Fma.is_available();
    let mut t = Tuning::new();
    t.set(Isa::Avx2Fma, 6, Kernel::Dit16);
    t.set(Isa::Avx2Fma, 8, Kernel::Dit8);
    t.set(isa, 8, Kernel::Dif16);

    let plan = ComplexFft::with_tuning(64, &t).unwrap();
    if fma {
        assert_eq!((plan.kernel(), plan.isa()), (Some(Kernel::Dit16), Isa::Avx2Fma));
    } else {
        assert_eq!((plan.kernel(), plan.isa()), (Some(Kernel::default_for_isa(64, isa)), isa), "ignored without FMA");
    }
    // the detected set's entry wins over the `avx2fma` one
    let plan = ComplexFft::with_tuning(256, &t).unwrap();
    assert_eq!((plan.kernel(), plan.isa()), (Some(Kernel::Dif16), isa));
    // no entry at all: the default class on the detected set
    let plan = ComplexFft::with_tuning(128, &t).unwrap();
    assert_eq!((plan.kernel(), plan.isa()), (Some(Kernel::default_for_isa(128, isa)), isa));
    // a mixed length is planned as `new` does, whatever the table
    assert_eq!(ComplexFft::with_tuning(12, &t).unwrap().isa(), ComplexFft::new(12).unwrap().isa());

    let n = 64;
    let plan = ComplexFft::with_tuning(n, &t).unwrap();
    let x: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.7).cos(), (i as f64 * 0.3).sin())).collect();
    for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
        let mut y = x.clone();
        let mut scratch = vec![Complex::default(); plan.scratch_len()];
        plan.process(&mut y, &mut scratch, dir, Scale::None).unwrap();
        for (k, got) in y.iter().enumerate() {
            let mut want = Complex::default();
            for (j, v) in x.iter().enumerate() {
                want = want + *v * Complex::expj(sign * 2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64);
            }
            assert!((*got - want).abs() < 1e-9 * n as f64, "bin {k} {dir:?}");
        }
    }
}

#[test]
fn ffttune_writes_a_table_that_the_library_reads() {
    let path = scratch_file("tune.txt");
    let out = Command::new(env!("CARGO_BIN_EXE_ffttune"))
        .args(["--min-log", "2", "--max-log", "9", "--repeats", "3", "--batch-ms", "1", "--out"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("the library accepts it"), "{stdout}");
    let t = Tuning::load(&path).unwrap();
    let isa = Isa::detect();
    assert_eq!(t.len(), 8);
    for log2n in 2..=9 {
        let kernel = t.kernel(isa, 1 << log2n).expect("an entry per length");
        assert!(Kernel::ALL.contains(&kernel));
        // and the plan of the table works
        let plan = ComplexFft::with_tuning(1 << log2n, &t).unwrap();
        assert_eq!(plan.kernel(), Some(kernel));
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("otfft-tuning 1\n# written by ffttune"), "{text}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn ffttune_refuses_bad_arguments() {
    for args in [
        vec!["--min-log", "0"],
        vec!["--min-log", "5", "--max-log", "4"],
        vec!["--isa", "mmx"],
        vec!["--repeats"],
        vec!["--bogus", "1"],
        vec!["--batch-ms", "0"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ffttune")).args(&args).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}: nothing measured");
    }
}
