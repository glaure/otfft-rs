//! Lengths that are not a power of two, made of the prime factors 2, 3, 5 and 7 (mixed radix).

use otfft_rs::{Complex, ComplexFft, Direction, Error, Isa, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<Complex> {
    (0..n).map(|i| Complex::new(((i * 7) % 11) as f64 - 5.0, ((i * 5) % 13) as f64 - 6.0)).collect()
}

fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len();
    let (mut re, mut im) = (0.0, 0.0);
    for (j, v) in x.iter().enumerate() {
        let w = Complex::expj(sign * 2.0 * PI * ((j * k) % n) as f64 / n as f64);
        let p = *v * w;
        re += p.re;
        im += p.im;
    }
    Complex::new(re, im)
}

/// Every length up to `limit` whose prime factors are 2, 3, 5 and 7 and that is not a power of two.
fn smooth_lengths(limit: usize) -> Vec<usize> {
    (3..=limit)
        .filter(|&n| !n.is_power_of_two())
        .filter(|&n| {
            let mut r = n;
            for p in [2, 3, 5, 7] {
                while r.is_multiple_of(p) {
                    r /= p;
                }
            }
            r == 1
        })
        .collect()
}

/// CFFT-14: every bin of the forward and the inverse transform matches the direct sum, with the
/// scale of each function, for every such length up to 400 (all combinations of the radices 2, 3,
/// 4, 5 and 7, and of the number of stages, odd or even).
#[test]
fn every_smooth_length_matches_the_direct_sum() {
    for n in smooth_lengths(400) {
        let input = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        assert_eq!(plan.len(), n);
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            for (scale, factor) in
                [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())]
            {
                let mut x = input.clone();
                let mut scratch = vec![Complex::default(); plan.scratch_len()];
                plan.process(&mut x, &mut scratch, dir, scale).unwrap();
                for (k, got) in x.iter().enumerate() {
                    let want = direct_bin(&input, k, sign);
                    let want = Complex::new(want.re * factor, want.im * factor);
                    assert!((*got - want).abs() < 1e-9 * n as f64 * factor.max(1e-3), "n={n} k={k} {dir:?} {scale:?}");
                }
            }
        }
    }
}

/// CFFT-4 for these lengths: `fwd` then `inv`, `fwd0` then `invn`, up to a few large lengths.
#[test]
fn forward_then_inverse_returns_the_signal() {
    for n in [3, 5, 6, 7, 9, 10, 12, 15, 100, 1000, 3 * 5 * 7 * 8, 3usize.pow(9), 5usize.pow(6), 7usize.pow(5), 2 * 3 * 5 * 7 * 64] {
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

/// A mixed-radix plan has no algorithm class and runs scalar stages; the power-of-two-only
/// functions refuse a length that is not a power of two.
#[test]
fn a_mixed_plan_has_no_class_and_the_class_functions_refuse_it() {
    let plan = ComplexFft::new(12).unwrap();
    assert_eq!(plan.kernel(), None);
    assert!(matches!(plan.isa(), Isa::Scalar | Isa::Sse2 | Isa::Avx2 | Isa::Avx512));
    assert_eq!(plan.isa(), Isa::detect());
    assert_eq!(
        ComplexFft::with_kernel(12, otfft_rs::Kernel::Dif4).unwrap_err(),
        Error::UnsupportedLength(12)
    );
}

/// ERR-2, ERR-3 for a mixed-radix plan.
#[test]
fn a_wrong_buffer_is_refused_and_nothing_changes() {
    let plan = ComplexFft::new(12).unwrap();
    let mut x = signal(12);
    let before = x.clone();
    let mut short = vec![Complex::default(); 8];
    assert_eq!(
        plan.process(&mut x, &mut short, Direction::Forward, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 12, got: 8 }
    );
    assert_eq!(x, before);
}

/// CFFT-20: a mixed-radix plan with each instruction set that this CPU has (`with_isa`) matches
/// the direct sum and gives the bits of the scalar plan, in both directions, with and without a
/// scale; `with_isa` refuses an unavailable set, `Avx2Fma` for a mixed length, and a length with
/// another prime factor.
#[test]
fn every_instruction_set_gives_the_scalar_bits_for_a_mixed_length() {
    let bits = |v: &[Complex]| v.iter().flat_map(|c| [c.re.to_bits(), c.im.to_bits()]).collect::<Vec<_>>();
    for n in [6usize, 12, 24, 30, 35, 49, 96, 210, 343, 480, 1000, 1008, 3375, 10080, 100_000] {
        let input = signal(n);
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            for scale in [Scale::None, Scale::Length] {
                let factor = if scale == Scale::Length { 1.0 / n as f64 } else { 1.0 };
                let run = |isa: Isa| {
                    let plan = ComplexFft::with_isa(n, isa).unwrap();
                    assert_eq!(plan.isa(), isa);
                    let mut x = input.clone();
                    let mut scratch = vec![Complex::default(); plan.scratch_len()];
                    plan.process(&mut x, &mut scratch, dir, scale).unwrap();
                    x
                };
                let scalar = run(Isa::Scalar);
                for k in [0, 1, n / 3, n - 1] {
                    let want = direct_bin(&input, k, sign);
                    let want = Complex::new(want.re * factor, want.im * factor);
                    assert!((scalar[k] - want).abs() < 1e-9 * n as f64 * factor.max(1e-3), "n={n} k={k} {dir:?}");
                }
                for isa in [Isa::Sse2, Isa::Neon, Isa::Avx2, Isa::Avx512] {
                    if isa.is_available() {
                        assert_eq!(bits(&run(isa)), bits(&scalar), "{isa:?} n={n} {dir:?} {scale:?}");
                    }
                }
            }
        }
    }
    for isa in Isa::ALL.iter().copied().filter(|i| !i.is_available()) {
        assert_eq!(ComplexFft::with_isa(12, isa).unwrap_err(), Error::IsaUnavailable(isa));
    }
    if Isa::Avx2Fma.is_available() {
        assert_eq!(ComplexFft::with_isa(12, Isa::Avx2Fma).unwrap_err(), Error::IsaUnavailable(Isa::Avx2Fma));
    }
    assert_eq!(ComplexFft::with_isa(11, Isa::Scalar).unwrap_err(), Error::UnsupportedLength(11));
    assert_eq!(ComplexFft::with_isa(0, Isa::Scalar).unwrap_err(), Error::UnsupportedLength(0));
    assert_eq!(ComplexFft::with_isa(64, Isa::Scalar).unwrap().isa(), Isa::Scalar);
}
