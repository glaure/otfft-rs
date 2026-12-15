//! Lengths with a prime factor above 7 (Bluestein's algorithm), primes among them.

use otfft_rs::{Complex, ComplexFft, Direction, Error, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<Complex> {
    (0..n).map(|i| Complex::new(((i * 7) % 11) as f64 - 5.0, ((i * 5) % 13) as f64 - 6.0)).collect()
}

fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len() as u64;
    let (mut re, mut im) = (0.0, 0.0);
    for (j, v) in x.iter().enumerate() {
        // `j * k` as `u64`: no overflow for lengths of 2^32
        let w = Complex::expj(sign * 2.0 * PI * ((j as u64 * k as u64) % n) as f64 / n as f64);
        let p = *v * w;
        re += p.re;
        im += p.im;
    }
    Complex::new(re, im)
}

fn has_large_prime_factor(n: usize) -> bool {
    let mut r = n;
    for p in [2, 3, 5, 7] {
        while r.is_multiple_of(p) {
            r /= p;
        }
    }
    r != 1
}

fn run(plan: &ComplexFft, input: &[Complex], dir: Direction, scale: Scale) -> Vec<Complex> {
    let mut x = input.to_vec();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut x, &mut scratch, dir, scale).unwrap();
    x
}

/// CFFT-15: every length up to 300 with a prime factor above 7 (all primes among them) matches the direct
/// sum in every bin, both directions, all three scales.
#[test]
fn every_length_with_a_large_prime_factor_matches_the_direct_sum() {
    for n in (11..=300).filter(|&n| has_large_prime_factor(n)) {
        let input = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        assert_eq!(plan.len(), n);
        assert_eq!(plan.kernel(), None);
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            for (scale, factor) in
                [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())]
            {
                let x = run(&plan, &input, dir, scale);
                for (k, got) in x.iter().enumerate() {
                    let want = direct_bin(&input, k, sign);
                    let want = Complex::new(want.re * factor, want.im * factor);
                    assert!((*got - want).abs() < 1e-9 * n as f64 * factor.max(1e-3), "n={n} k={k} {dir:?} {scale:?}");
                }
            }
        }
    }
}

/// CFFT-15: lengths where the index product `j * k` is above `2^31` (the C++ issue #16, an `int`
/// overflow) work: primes 46349 and 65537, and a product of large primes. A sample of bins matches the
/// direct sum, and `fwd` then `inv` gives back the input.
#[test]
fn large_lengths_with_big_index_products() {
    for n in [46349usize, 65537, 11 * 13 * 17 * 19 * 23] {
        let input = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        let x = run(&plan, &input, Direction::Forward, Scale::None);
        for k in [0, 1, 2, n / 3, n / 2, n - 2, n - 1] {
            let want = direct_bin(&input, k, -1.0);
            assert!((x[k] - want).abs() < 1e-9 * n as f64, "n={n} k={k}");
        }
        let y = run(&plan, &x, Direction::Inverse, Scale::Length);
        let err = input.iter().zip(&y).map(|(a, b)| (*a - *b).abs()).fold(0.0, f64::max);
        assert!(err < 1e-10, "n={n} err={err}");
    }
}

/// CFFT-4 for these lengths: `fwd` then `inv`, `fwd0` then `invn`.
#[test]
fn forward_then_inverse_returns_the_signal() {
    for n in [11usize, 13, 22, 101, 1009, 10007, 100003] {
        let input = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        let mut x = input.clone();
        plan.fwd_alloc(&mut x);
        plan.inv_alloc(&mut x);
        let err = input.iter().zip(&x).map(|(a, b)| (*a - *b).abs()).fold(0.0, f64::max);
        assert!(err < 1e-12 * n as f64, "fwd,inv n={n} err={err}");
        let mut x = input.clone();
        plan.fwd0_alloc(&mut x);
        plan.invn_alloc(&mut x);
        let err = input.iter().zip(&x).map(|(a, b)| (*a - *b).abs()).fold(0.0, f64::max);
        assert!(err < 1e-12 * n as f64, "fwd0,invn n={n} err={err}");
    }
}

/// CFFT-15: the transform of a large prime length takes `O(N log N)`: 2^17 + 1 ... a prime of about
/// 10^6 finishes in well under the time of a direct sum (which is `10^12` operations).
#[test]
fn a_prime_of_a_million_is_fast() {
    let n = 1_000_003; // a prime
    let input = signal(n);
    let plan = ComplexFft::new(n).unwrap();
    let start = std::time::Instant::now();
    let x = run(&plan, &input, Direction::Forward, Scale::None);
    assert!(start.elapsed().as_secs() < 10, "took {:?}", start.elapsed());
    for k in [0, 5, n / 2, n - 1] {
        assert!((x[k] - direct_bin(&input, k, -1.0)).abs() < 1e-8 * n as f64, "k={k}");
    }
}

/// Zero is refused, the buffers of the wrong length are refused with the scratch length of the plan
/// (which is not `len()` for Bluestein), and nothing changes.
#[test]
fn zero_is_refused_and_wrong_buffers_change_nothing() {
    assert_eq!(ComplexFft::new(0).unwrap_err(), Error::UnsupportedLength(0));
    let plan = ComplexFft::new(11).unwrap();
    assert_eq!(plan.scratch_len(), 2 * 24); // L = 24 for 11 (D64), not the power of two 32
    let mut x = signal(11);
    let before = x.clone();
    let mut short = vec![Complex::default(); 11]; // the length of x, not of the scratch buffer
    assert_eq!(
        plan.process(&mut x, &mut short, Direction::Forward, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 48, got: 11 }
    );
    assert_eq!(x, before);
}

/// CFFT-15 with the padded length of D64: 100003 pads to 201600 and 140009 to 282240 (not to a power
/// of two); sampled bins match the direct sum and the round trip returns the signal.
#[test]
fn a_smooth_padded_length_matches_the_direct_sum_and_round_trips() {
    for n in [100_003usize, 140_009] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        let y = run(&plan, &x, Direction::Forward, Scale::Length);
        for k in [0usize, 1, 2, 3, n / 3, n / 2, n - 2, n - 1] {
            let want = direct_bin(&x, k, -1.0);
            let err = (y[k] - Complex::new(want.re / n as f64, want.im / n as f64)).abs();
            assert!(err < 1e-9, "n {n} bin {k}: err {err}");
        }
        let back = run(&plan, &y, Direction::Inverse, Scale::None);
        for (a, b) in back.iter().zip(&x) {
            assert!((*a - *b).abs() < 1e-8, "n {n}");
        }
    }
}
