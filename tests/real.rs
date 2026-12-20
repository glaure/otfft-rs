//! The real FFT against the direct sum, and its refusals.

use otfft_rs::{Complex, Error, RealFft, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<f64> {
    (0..n).map(|i| ((i * 7) % 11) as f64 - 5.0 + 0.25 * ((i * 3) % 5) as f64).collect()
}

/// Direct DFT sum of one bin of a real signal, `sign` -1 forward, +1 inverse, no scale.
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

fn as_complex(x: &[f64]) -> Vec<Complex> {
    x.iter().map(|&v| Complex::new(v, 0.0)).collect()
}

/// RFFT-1, RFFT-4: every bin of the forward transform, the upper half too, matches the direct
/// sum, with the scale of each function; the input is not changed.
#[test]
fn forward_matches_the_direct_sum_in_every_bin() {
    for log_n in 1..=11 {
        let n = 1usize << log_n;
        let input = signal(n);
        let complex = as_complex(&input);
        let plan = RealFft::new(n).unwrap();
        for (scale, factor) in
            [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())]
        {
            let mut y = vec![Complex::new(f64::NAN, f64::NAN); n];
            plan.process_fwd(&input, &mut y, scale).unwrap();
            assert_eq!(input, signal(n));
            for (k, got) in y.iter().enumerate() {
                let want = direct_bin(&complex, k, -1.0);
                let want = Complex::new(want.re * factor, want.im * factor);
                assert!((*got - want).abs() < 1e-9 * n as f64 * factor.max(1e-3), "n={n} k={k} {scale:?}");
            }
        }
    }
}

/// RFFT-2: the inverse of a spectrum matches the direct inverse sum (real part), with the scale of
/// each function.
#[test]
fn inverse_matches_the_direct_sum() {
    for log_n in 1..=10 {
        let n = 1usize << log_n;
        let spectrum_of = |x: &[f64]| -> Vec<Complex> {
            let c = as_complex(x);
            (0..n).map(|k| direct_bin(&c, k, -1.0)).collect()
        };
        let input = signal(n);
        let spectrum = spectrum_of(&input);
        let plan = RealFft::new(n).unwrap();
        for (scale, factor) in
            [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())]
        {
            let mut x = spectrum.clone();
            let mut y = vec![f64::NAN; n];
            plan.process_inv(&mut x, &mut y, scale).unwrap();
            for (j, got) in y.iter().enumerate() {
                // the inverse of the spectrum of `input`, before scaling, is `n * input`
                let want = direct_bin(&spectrum, j, 1.0).re * factor;
                assert!((got - want).abs() < 1e-9 * n as f64 * factor.max(1e-3), "n={n} j={j} {scale:?}");
                assert!((direct_bin(&spectrum, j, 1.0).re - n as f64 * input[j]).abs() < 1e-9 * n as f64);
            }
        }
    }
}

/// RFFT-4, the scales of CFFT-5: `fwd` then `inv`, `fwd0` then `invn`, `fwdu` then `invu` give
/// the signal back, up to length 2^16.
#[test]
fn forward_then_inverse_returns_the_signal() {
    for log_n in 1..=16 {
        let n = 1usize << log_n;
        let input = signal(n);
        let plan = RealFft::new(n).unwrap();
        for pair in 0..3 {
            let mut y = vec![Complex::default(); n];
            match pair {
                0 => plan.fwd(&input, &mut y),
                1 => plan.fwd0(&input, &mut y),
                _ => plan.fwdu(&input, &mut y),
            }
            let mut out = vec![0.0; n];
            match pair {
                0 => plan.inv(&mut y, &mut out),
                1 => plan.invn(&mut y, &mut out),
                _ => plan.invu(&mut y, &mut out),
            }
            let err = input.iter().zip(&out).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(err < 1e-12 * n as f64, "n={n} pair={pair} err={err}");
        }
    }
}

/// RFFT-1: the spectrum of a real signal is conjugate symmetric, bin 0 and bin N/2 are real.
#[test]
fn the_spectrum_is_conjugate_symmetric() {
    for log_n in 1..=12 {
        let n = 1usize << log_n;
        let mut y = vec![Complex::default(); n];
        RealFft::new(n).unwrap().fwd0(&signal(n), &mut y);
        assert_eq!(y[0].im, 0.0, "n={n}");
        assert_eq!(y[n / 2].im, 0.0, "n={n}");
        for k in 1..n {
            assert_eq!(y[n - k], y[k].conj(), "n={n} k={k}");
        }
    }
}

/// RFFT-3, RFFT-12: the smallest length is 2; odd lengths, 0 and 1 are refused.
#[test]
fn n_equal_two_works_and_odd_lengths_are_refused() {
    let plan = RealFft::new(2).unwrap();
    let mut y = vec![Complex::default(); 2];
    plan.fwd0(&[3.0, 5.0], &mut y);
    assert_eq!(y, [Complex::new(8.0, 0.0), Complex::new(-2.0, 0.0)]);
    let mut out = [0.0; 2];
    plan.invn(&mut y, &mut out);
    assert_eq!(out, [3.0, 5.0]);
    for n in [0usize, 1, 3, 5, 7, 99, 1001] {
        assert_eq!(RealFft::new(n).unwrap_err(), Error::UnsupportedLength(n));
    }
}

/// ERR-2, ERR-3 for the real FFT: a buffer of the wrong length is refused and nothing changes.
#[test]
fn a_wrong_buffer_is_refused_and_nothing_changes() {
    let plan = RealFft::new(8).unwrap();
    let x = vec![1.0; 8];
    let mut y = vec![Complex::new(7.0, 7.0); 7];
    assert_eq!(
        plan.process_fwd(&x, &mut y, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 8, got: 7 }
    );
    assert!(y.iter().all(|v| *v == Complex::new(7.0, 7.0)));
    assert_eq!(
        plan.process_fwd(&x[..6], &mut [Complex::default(); 8], Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 8, got: 6 }
    );
    let mut spectrum = vec![Complex::new(1.0, 2.0); 8];
    let mut out = vec![9.0; 5];
    assert_eq!(
        plan.process_inv(&mut spectrum, &mut out, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 8, got: 5 }
    );
    assert!(spectrum.iter().all(|v| *v == Complex::new(1.0, 2.0)));
    assert!(out.iter().all(|v| *v == 9.0));
}

/// Every instruction set that this CPU has gives the result of the direct sum, and the same bits as
/// the scalar one (`Avx2fma`: the same up to rounding, D24), for both directions and the three
/// scales, lengths 2 to 2^11 (D42). The split step of AVX2 does pairs of bins, so the short lengths
/// cover its scalar remainder.
#[test]
fn every_isa_gives_the_scalar_bits_and_the_direct_sum() {
    use otfft_rs::{Isa, Kernel};
    for &isa in Isa::ALL.iter().filter(|i| i.is_available()) {
        for log_n in 1..=11 {
            let n = 1usize << log_n;
            let input = signal(n);
            let scalar = RealFft::with_kernel_isa(n, Kernel::Dif4, Isa::Scalar).unwrap();
            let plan = RealFft::with_kernel_isa(n, Kernel::Dif4, isa).unwrap();
            assert_eq!(plan.isa(), isa);
            for scale in [Scale::None, Scale::Length, Scale::Unitary] {
                let (mut got, mut want) = (vec![Complex::default(); n], vec![Complex::default(); n]);
                plan.process_fwd(&input, &mut got, scale).unwrap();
                scalar.process_fwd(&input, &mut want, scale).unwrap();
                let largest = want.iter().map(|v| v.abs()).fold(1.0, f64::max);
                if isa == Isa::Avx2Fma {
                    let diff = got.iter().zip(&want).map(|(a, b)| (*a - *b).abs()).fold(0.0, f64::max);
                    assert!(diff < 1e-13 * largest, "fwd {isa:?} n={n} {scale:?}");
                } else {
                    assert_eq!(got, want, "fwd {isa:?} n={n} {scale:?}: not the scalar bits");
                }
                let (mut x1, mut x2) = (want.clone(), want.clone());
                let (mut y1, mut y2) = (vec![0.0; n], vec![0.0; n]);
                plan.process_inv(&mut x1, &mut y1, scale).unwrap();
                scalar.process_inv(&mut x2, &mut y2, scale).unwrap();
                let largest = y2.iter().map(|v| v.abs()).fold(1.0, f64::max);
                if isa == Isa::Avx2Fma {
                    let diff = y1.iter().zip(&y2).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    assert!(diff < 1e-13 * largest, "inv {isa:?} n={n} {scale:?}");
                } else {
                    assert_eq!(y1, y2, "inv {isa:?} n={n} {scale:?}: not the scalar bits");
                }
            }
        }
    }
}

/// D139: `RealFft::new` reads its input in the first stage of the half plan with no copy first, also where
/// the half plan is a one-function transform (64 and 128 with AVX2, D138), and its split takes the scale as a
/// constant: from 2^7 to 2^12, in all three scales, the forward transform has the bits of the plan of the same
/// class and instruction set from `with_kernel_isa` (stages one by one) and matches the direct sum. (Below 2^7
/// the half plan is a straight-line or register transform, D49, D58, whose rounding differs from the stages.)
#[test]
fn new_reads_its_input_directly_and_keeps_the_bits_of_its_class() {
    use otfft_rs::{ComplexFft, Isa};
    let isa = Isa::detect();
    for log_n in 7..=12 {
        let n = 1usize << log_n;
        let input = signal(n);
        let kernel = ComplexFft::new(n / 2).unwrap().kernel().unwrap();
        let (plan, same) = (RealFft::new(n).unwrap(), RealFft::with_kernel_isa(n, kernel, isa).unwrap());
        for scale in [Scale::None, Scale::Length, Scale::Unitary] {
            let (mut got, mut want) = (vec![Complex::default(); n], vec![Complex::default(); n]);
            plan.process_fwd(&input, &mut got, scale).unwrap();
            same.process_fwd(&input, &mut want, scale).unwrap();
            assert_eq!(got, want, "n={n} {scale:?}");
            let k = match scale {
                Scale::None => 1.0,
                Scale::Length => 1.0 / n as f64,
                Scale::Unitary => 1.0 / (n as f64).sqrt(),
            };
            let x = as_complex(&input);
            for (bin, v) in got.iter().enumerate() {
                let w = direct_bin(&x, bin, -1.0);
                assert!((*v - Complex::new(w.re * k, w.im * k)).abs() < 1e-9 * n as f64 * k, "n={n} bin {bin} {scale:?}");
            }
        }
    }
}
