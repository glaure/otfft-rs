//! The real FFT and the DCT-II for even lengths that are not a power of two (D53): the complex
//! transform of length `N/2` inside is a mixed-radix or a Bluestein plan.

use otfft_rs::{Complex, Error, RealDct, RealFft, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<f64> {
    (0..n).map(|i| ((i * 7) % 11) as f64 - 5.0 + 0.25 * ((i * 3) % 5) as f64 + (i as f64 * 0.1).sin()).collect()
}

fn direct_bin(x: &[f64], k: usize) -> Complex {
    let n = x.len();
    let mut s = Complex::default();
    for (j, v) in x.iter().enumerate() {
        s = s + Complex::expj(-2.0 * PI * ((j as u64 * k as u64) % n as u64) as f64 / n as f64) * Complex::new(*v, 0.0);
    }
    s
}

fn direct_dct(x: &[f64], k: usize) -> f64 {
    let n = x.len();
    x.iter().enumerate().map(|(i, v)| v * (PI * (i as f64 + 0.5) * k as f64 / n as f64).cos()).sum()
}

/// Every even length from 2 to 260: mixed radix (half 2^a 3^b 5^c 7^d) and Bluestein (a larger prime
/// factor) inside; all bins, all three scales.
#[test]
fn every_even_length_matches_the_direct_sum() {
    for n in (2..=260).step_by(2) {
        let x = signal(n);
        let plan = RealFft::new(n).unwrap();
        for (scale, f) in [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())] {
            let mut y = vec![Complex::new(f64::NAN, f64::NAN); n];
            plan.process_fwd(&x, &mut y, scale).unwrap();
            for (k, got) in y.iter().enumerate() {
                let want = direct_bin(&x, k);
                let want = Complex::new(want.re * f, want.im * f);
                assert!((*got - want).abs() < 1e-9 * n as f64, "n {n} {scale:?} bin {k}: {got:?} {want:?}");
            }
        }
    }
}

/// The inverse undoes the forward transform and matches the direct inverse sum; `inv` destroys its input.
#[test]
fn the_inverse_round_trips_and_matches_the_direct_sum() {
    for n in (2..=260).step_by(2) {
        let x = signal(n);
        let plan = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        plan.fwd0(&x, &mut y);
        let spectrum = y.clone();
        let mut back = vec![0.0; n];
        plan.invn(&mut y, &mut back);
        for (a, b) in back.iter().zip(&x) {
            assert!((a - b).abs() < 1e-9, "n {n}: {a} {b}");
        }
        // the inverse of a spectrum without scale is `n` times the signal
        let mut y = spectrum;
        plan.inv(&mut y, &mut back);
        for (a, b) in back.iter().zip(&x) {
            assert!((a - n as f64 * b).abs() < 1e-8 * n as f64, "n {n}");
        }
    }
}

/// Long lengths: `2 * 10007` (the half is a Bluestein plan, which needs a larger scratch buffer),
/// `2 * 3^9` and `2 * 7^5` (mixed radix), `2 * 3 * 11 * 13 * 17`; sample bins and the round trip.
#[test]
fn long_lengths_with_bluestein_and_mixed_halves() {
    for n in [2 * 10_007, 2 * 19_683, 2 * 16_807, 2 * 3 * 11 * 13 * 17] {
        let x = signal(n);
        let plan = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        plan.fwd0(&x, &mut y);
        for k in [0, 1, 2, 17, n / 4, n / 2 - 1, n / 2, n / 2 + 1, n - 1] {
            let want = direct_bin(&x, k);
            assert!((y[k] - want).abs() < 1e-8 * n as f64, "n {n} bin {k}");
        }
        let mut back = vec![0.0; n];
        plan.invn(&mut y, &mut back);
        for (a, b) in back.iter().zip(&x) {
            assert!((a - b).abs() < 1e-8, "n {n}");
        }
    }
}

#[test]
fn odd_lengths_and_zero_and_one_are_still_refused() {
    for n in [0usize, 1, 3, 9, 33, 10_007] {
        assert_eq!(RealFft::new(n).unwrap_err(), Error::UnsupportedLength(n));
    }
    for n in [0usize, 3, 9, 33, 10_007] {
        assert_eq!(RealDct::new(n).unwrap_err(), Error::UnsupportedLength(n));
    }
    // a plan with a class stays for powers of two
    assert!(RealFft::with_kernel_isa(12, otfft_rs::Kernel::Dif4, otfft_rs::Isa::Scalar).is_err());
}

#[test]
fn the_dct_matches_the_direct_sum_and_round_trips_for_even_lengths() {
    for n in (2..=130).step_by(2).chain([10_006, 1000, 2520]) {
        let x = signal(n);
        let plan = RealDct::new(n).unwrap();
        let mut y = x.clone();
        plan.fwd0_alloc(&mut y);
        let ks: Vec<usize> = if n <= 130 { (0..n).collect() } else { vec![0, 1, 2, 3, n / 3, n / 2, n - 1] };
        for k in ks {
            let want = direct_dct(&x, k);
            assert!((y[k] - want).abs() < 1e-9 * n as f64, "n {n} bin {k}: {} {want}", y[k]);
        }
        let mut z = x.clone();
        plan.fwd_alloc(&mut z);
        plan.inv_alloc(&mut z);
        for (a, b) in z.iter().zip(&x) {
            assert!((a - b).abs() < 1e-9, "n {n}");
        }
    }
}
