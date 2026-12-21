//! Two-phase transform of a length that is not a power of two (D60): the results are those of the
//! direct sum.

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Scale};

fn signal(n: usize) -> Vec<Complex> {
    (0..n)
        .map(|i| Complex::new((i as f64 * 0.37).sin() + 0.1 * (i % 7) as f64, (i as f64 * 0.11).cos()))
        .collect()
}

fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len();
    let mut s = Complex::default();
    for (j, v) in x.iter().enumerate() {
        let t = (j as u64 * k as u64) % n as u64;
        s = s + *v * Complex::expj(sign * 2.0 * std::f64::consts::PI * t as f64 / n as f64);
    }
    s
}

fn run(plan: &ComplexFft, x: &[Complex], dir: Direction, scale: Scale) -> Vec<Complex> {
    let mut v = x.to_vec();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut v, &mut scratch, dir, scale).unwrap();
    v
}

fn assert_close(got: Complex, want: Complex, n: usize, what: &str) {
    let err = (got - want).abs();
    assert!(err < 1e-9 * n as f64, "{what}: got {got:?} want {want:?} err {err}");
}

/// The mixed two-phase transform runs where `detect` gives AVX2 stages with the scalar bits (`Avx2`, `Avx512`).
fn avx2() -> bool {
    matches!(Isa::detect(), Isa::Avx2 | Isa::Avx512)
}

#[test]
fn every_split_matches_the_direct_sum_in_both_directions_and_all_scales() {
    if !avx2() {
        return;
    }
    // 1260 = 35 x 36, 1536 = 32 x 48, 2520 = 45 x 56, 3969 = 63 x 63 (odd)
    for n in [1260usize, 1536, 2520, 3969, 5000] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap().with_threads_from(1, 0);
        assert!(plan.is_two_phase(), "n {n}");
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            for (scale, f) in [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())] {
                let y = run(&plan, &x, dir, scale);
                for (k, &got) in y.iter().enumerate() {
                    let want = direct_bin(&x, k, sign);
                    let want = Complex::new(want.re * f, want.im * f);
                    assert_close(got, want, n, &format!("n {n} bin {k}"));
                }
            }
        }
    }
}

#[test]
fn new_runs_it_in_its_range_and_only_there() {
    if !avx2() {
        return;
    }
    for n in [1_000_000usize, 540_000, 6_400_000, 16_000_000] {
        assert!(ComplexFft::new(n).unwrap().is_two_phase(), "n {n}");
    }
    // below the range, above it, in it but with a prime factor above 7 (Bluestein), a prime
    for n in [100_000usize, 518_400, 16_200_000, 524_300, 1009, 3 << 20] {
        assert!(!ComplexFft::new(n).unwrap().is_two_phase(), "n {n}");
    }
    // `with_threads(0)` takes it back to the plain plan
    assert!(!ComplexFft::new(1_000_000).unwrap().with_threads(0).is_two_phase());
}

#[test]
fn large_lengths_match_the_direct_sum_and_round_trip() {
    // 6.4 million splits as 2000 x 3200 (not 2500 x 2560, a 4 KiB stride, D62)
    for n in [1_000_000usize, 6_400_000] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        if avx2() {
            assert!(plan.is_two_phase());
        }
        let y = run(&plan, &x, Direction::Forward, Scale::Length);
        for k in [0usize, 1, 2, 999, 1000, 1001, 123_456, n / 2, n - 1] {
            let want = direct_bin(&x, k, -1.0);
            assert_close(y[k], Complex::new(want.re / n as f64, want.im / n as f64), n, &format!("n {n} bin {k}"));
        }
        let back = run(&plan, &y, Direction::Inverse, Scale::None);
        for (a, b) in back.iter().zip(&x) {
            assert!((*a - *b).abs() < 1e-9);
        }
    }
}

#[test]
fn the_real_fft_of_two_million_reads_the_input_in_phase_1_and_matches_the_direct_sum() {
    let n = 2_000_000usize;
    let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.1 * (i % 5) as f64).collect();
    let plan = otfft_rs::RealFft::new(n).unwrap();
    let mut y = vec![Complex::default(); n];
    plan.fwd0(&x, &mut y);
    for k in [0usize, 1, 5, 1000, n / 4, n / 2, n / 2 + 3, n - 1] {
        let mut want = Complex::default();
        for (j, v) in x.iter().enumerate() {
            let t = (j as u64 * k as u64) % n as u64;
            want = want + Complex::expj(-2.0 * std::f64::consts::PI * t as f64 / n as f64) * Complex::new(*v, 0.0);
        }
        assert_close(y[k], want, n, &format!("real bin {k}"));
    }
}
