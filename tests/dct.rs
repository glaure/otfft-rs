//! The DCT-II against the direct sum, and its refusals.

use otfft_rs::{Complex, Direction, Error, RealDct, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<f64> {
    (0..n).map(|i| ((i * 7) % 11) as f64 - 5.0 + 0.25 * ((i * 3) % 5) as f64).collect()
}

/// `sum over n of x[n] cos(pi (n + 1/2) k / N)`, the DCT-II of the C++ library without scale.
fn direct_dct(x: &[f64], k: usize) -> f64 {
    let n = x.len();
    x.iter().enumerate().map(|(j, v)| v * (PI * (j as f64 + 0.5) * k as f64 / n as f64).cos()).sum()
}

/// `X[0] + 2 sum over k >= 1 of X[k] cos(pi (n + 1/2) k / N)`, the inverse without scale.
fn direct_inverse(x: &[f64], j: usize) -> f64 {
    let n = x.len();
    x[0] + 2.0
        * (1..n).map(|k| x[k] * (PI * (j as f64 + 0.5) * k as f64 / n as f64).cos()).sum::<f64>()
}

/// DCT-1, DCT-4: every coefficient of `fwd0` matches the direct sum, `fwd` and `fwdn` are that divided
/// by N, lengths 1 to 2^11.
#[test]
fn forward_matches_the_direct_sum() {
    for log_n in 0..=11 {
        let n = 1usize << log_n;
        let input = signal(n);
        let plan = RealDct::new(n).unwrap();
        for (name, factor) in [("fwd0", 1.0), ("fwd", 1.0 / n as f64), ("fwdn", 1.0 / n as f64)] {
            let mut x = input.clone();
            match name {
                "fwd0" => plan.fwd0_alloc(&mut x),
                "fwd" => plan.fwd_alloc(&mut x),
                _ => plan.fwdn_alloc(&mut x),
            }
            for (k, got) in x.iter().enumerate() {
                let want = direct_dct(&input, k) * factor;
                assert!((got - want).abs() < 1e-10 * n as f64 * factor.max(1e-3), "{name} n={n} k={k}");
            }
        }
    }
}

/// DCT-4: `inv` and `inv0` do not scale, `invn` divides by N; the sum is the inverse of the DCT-II.
#[test]
fn inverse_matches_the_direct_sum() {
    for log_n in 0..=10 {
        let n = 1usize << log_n;
        let input = signal(n);
        let plan = RealDct::new(n).unwrap();
        for (name, factor) in [("inv", 1.0), ("inv0", 1.0), ("invn", 1.0 / n as f64)] {
            let mut x = input.clone();
            match name {
                "inv" => plan.inv_alloc(&mut x),
                "inv0" => plan.inv0_alloc(&mut x),
                _ => plan.invn_alloc(&mut x),
            }
            for (j, got) in x.iter().enumerate() {
                // N = 1 is the identity; for N >= 2 the sum above (its `X[0]` has weight 1)
                let want = if n == 1 { input[0] } else { direct_inverse(&input, j) } * factor;
                assert!((got - want).abs() < 1e-10 * n as f64 * factor.max(1e-3), "{name} n={n} j={j}");
            }
        }
    }
}

/// DCT-4, DCT-7: `inv` after `fwd` and `invn` after `fwd0` give back the input, lengths 1 to 2^16.
#[test]
fn forward_then_inverse_returns_the_signal() {
    for log_n in 0..=16 {
        let n = 1usize << log_n;
        let input = signal(n);
        let plan = RealDct::new(n).unwrap();
        for pair in 0..2 {
            let mut x = input.clone();
            if pair == 0 {
                plan.fwd_alloc(&mut x);
                plan.inv_alloc(&mut x);
            } else {
                plan.fwd0_alloc(&mut x);
                plan.invn_alloc(&mut x);
            }
            let err = input.iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(err < 1e-12 * n as f64, "n={n} pair={pair} err={err}");
        }
    }
}

/// DCT-1: a constant input has only coefficient 0 (the sum of the values); an alternating one has all
/// of its energy at the end of the spectrum.
#[test]
fn constant_and_alternating_inputs() {
    let n = 64;
    let plan = RealDct::new(n).unwrap();
    let mut x = vec![3.0; n];
    plan.fwd0_alloc(&mut x);
    assert!((x[0] - 3.0 * n as f64).abs() < 1e-12);
    assert!(x[1..].iter().all(|v| v.abs() < 1e-10));
    let mut x: Vec<f64> = (0..n).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
    plan.fwd0_alloc(&mut x);
    assert!(x[..n - 1].iter().map(|v| v.abs()).fold(0.0, f64::max) < n as f64 / 2.0);
    let direct: Vec<f64> =
        (0..n).map(|k| direct_dct(&(0..n).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect::<Vec<_>>(), k)).collect();
    assert!(x.iter().zip(&direct).all(|(a, b)| (a - b).abs() < 1e-10));
}

/// DCT-3 and its relatives: the smallest lengths work, lengths that are not a power of two are refused.
#[test]
fn small_lengths_work_and_other_lengths_are_refused() {
    let plan = RealDct::new(1).unwrap();
    let mut x = [5.0];
    plan.fwd0_alloc(&mut x);
    assert_eq!(x, [5.0]);
    let plan = RealDct::new(2).unwrap();
    let mut x = [3.0, 5.0];
    plan.fwd0_alloc(&mut x);
    assert!((x[0] - 8.0).abs() < 1e-14 && (x[1] - (3.0 - 5.0) * (PI / 4.0).cos()).abs() < 1e-14);
    plan.invn_alloc(&mut x);
    assert!((x[0] - 3.0).abs() < 1e-14 && (x[1] - 5.0).abs() < 1e-14);
    for n in [0usize, 3, 6, 12, 100] {
        assert_eq!(RealDct::new(n).unwrap_err(), Error::UnsupportedLength(n));
    }
}

/// ERR-2, ERR-3 for the DCT: a buffer of the wrong length is refused and nothing changes. `process`
/// with the work buffers of the plan gives what the `_alloc` function gives.
#[test]
fn process_matches_the_alloc_functions_and_refuses_wrong_buffers() {
    let plan = RealDct::new(16).unwrap();
    let input = signal(16);
    let (mut a, mut b) = (input.clone(), input.clone());
    plan.fwd0_alloc(&mut a);
    let (mut y, mut z) = (vec![0.0; plan.scratch_len()], vec![Complex::default(); plan.scratch_len()]);
    plan.process(&mut b, &mut y, &mut z, Direction::Forward, Scale::None).unwrap();
    assert_eq!(a, b);
    let mut short = vec![1.0; 15];
    assert_eq!(
        plan.process(&mut short, &mut y, &mut z, Direction::Forward, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 16, got: 15 }
    );
    assert!(short.iter().all(|v| *v == 1.0));
    let mut x = input.clone();
    assert_eq!(
        plan.process(&mut x, &mut y[..8], &mut z, Direction::Inverse, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 16, got: 8 }
    );
    assert_eq!(x, input);
}
