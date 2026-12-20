//! The real FFT with its half plan on threads (RFFT-14, D98): the results are those of the direct sum.

use otfft_rs::{Complex, ComplexFft, Kernel, RealFft, Scale};
use std::f64::consts::PI;

fn signal(n: usize) -> Vec<f64> {
    (0..n).map(|i| (i as f64 * 0.37).sin() + 0.1 * (i % 7) as f64 - 0.3 * ((i * 3) % 5) as f64).collect()
}

/// Direct DFT sum of one bin of a real signal, `sign` -1 forward, +1 inverse, no scale.
fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len();
    let (mut re, mut im) = (0.0, 0.0);
    for (j, v) in x.iter().enumerate() {
        let w = Complex::expj(sign * 2.0 * PI * ((j as u64 * k as u64) % n as u64) as f64 / n as f64);
        let p = *v * w;
        re += p.re;
        im += p.im;
    }
    Complex::new(re, im)
}

fn assert_close(got: Complex, want: Complex, n: usize, what: &str) {
    let err = (got - want).abs();
    assert!(err < 1e-9 * n as f64, "{what}: got {got:?} want {want:?} err {err}");
}

const SCALES: [Scale; 3] = [Scale::None, Scale::Length, Scale::Unitary];

fn factor(scale: Scale, n: usize) -> f64 {
    match scale {
        Scale::None => 1.0,
        Scale::Length => 1.0 / n as f64,
        Scale::Unitary => 1.0 / (n as f64).sqrt(),
    }
}

/// Forward: every bin, the upper half too, with every scale, for 1 to 64 threads; the input is kept.
#[test]
fn forward_on_threads_matches_the_direct_sum() {
    for log2n in 3..=11 {
        let n = 1usize << log2n;
        let x = signal(n);
        let xc: Vec<Complex> = x.iter().map(|&v| Complex::new(v, 0.0)).collect();
        let want: Vec<Complex> = (0..n).map(|k| direct_bin(&xc, k, -1.0)).collect();
        for threads in [1, 2, 3, 4, 7, 64] {
            let plan = RealFft::new(n).unwrap().with_threads_from(threads, 0);
            assert!(plan.is_two_phase(), "n {n}");
            assert_eq!(plan.threads(), threads);
            for scale in SCALES {
                let f = factor(scale, n);
                let mut y = vec![Complex::new(f64::NAN, f64::NAN); n];
                plan.process_fwd(&x, &mut y, scale).unwrap();
                for (k, (&got, w)) in y.iter().zip(&want).enumerate() {
                    assert_close(got, Complex::new(w.re * f, w.im * f), n, &format!("n {n} threads {threads} {scale:?} bin {k}"));
                }
            }
            assert_eq!(x, signal(n));
        }
    }
}

/// Inverse: the real values of the direct sum of a conjugate-symmetric spectrum, every scale.
#[test]
fn inverse_on_threads_matches_the_direct_sum() {
    for log2n in 3..=11 {
        let n = 1usize << log2n;
        let x = signal(n);
        let mut spectrum = vec![Complex::default(); n];
        RealFft::new(n).unwrap().process_fwd(&x, &mut spectrum, Scale::None).unwrap();
        let want: Vec<f64> = (0..n).map(|j| direct_bin(&spectrum, j, 1.0).re).collect();
        for threads in [1, 2, 4, 7] {
            let plan = RealFft::new(n).unwrap().with_threads_from(threads, 0);
            for scale in SCALES {
                let f = factor(scale, n);
                let mut s = spectrum.clone();
                let mut y = vec![f64::NAN; n];
                plan.process_inv(&mut s, &mut y, scale).unwrap();
                for (j, (&got, &w)) in y.iter().zip(&want).enumerate() {
                    let err = (got - w * f).abs();
                    assert!(err < 1e-9 * n as f64, "n {n} threads {threads} {scale:?} value {j}: err {err}");
                }
            }
        }
    }
}

/// The classes and instruction sets keep their meaning on threads: each matches the plain plan.
#[test]
fn every_class_on_threads_gives_the_plain_result() {
    let n = 1 << 12;
    let x = signal(n);
    for isa in otfft_rs::Isa::ALL.iter().copied().filter(|i| i.is_available()) {
        for &k in Kernel::ALL {
            let plain = RealFft::with_kernel_isa(n, k, isa).unwrap();
            let threaded = RealFft::with_kernel_isa(n, k, isa).unwrap().with_threads_from(3, 0);
            assert!(threaded.is_two_phase());
            let (mut a, mut b) = (vec![Complex::default(); n], vec![Complex::default(); n]);
            plain.process_fwd(&x, &mut a, Scale::Length).unwrap();
            threaded.process_fwd(&x, &mut b, Scale::Length).unwrap();
            for (p, q) in a.iter().zip(&b) {
                assert!((*p - *q).abs() < 1e-12, "{isa:?} {k:?}");
            }
        }
    }
}

/// D118: `with_threads` runs on two or more threads from `RealFft::THREADS_MIN_LEN` (2^18) with
/// `RealFft::min_threads`, that of the half plan, except 6 at 2^18 where the half plan takes 5 (D149);
/// 0 threads, fewer threads and shorter lengths keep the plain plan, 2^17 included, although its half plan
/// alone would take threads.
#[test]
fn with_threads_follows_the_half_plan() {
    let min = RealFft::THREADS_MIN_LEN;
    assert_eq!(min, 1 << 18);
    assert_eq!(RealFft::min_threads(1 << 17), None);
    assert_eq!(RealFft::min_threads(1 << 18), Some(6));
    assert_eq!(RealFft::min_threads(1 << 19), Some(3));
    assert_eq!(RealFft::min_threads(1 << 20), Some(2));
    assert!(ComplexFft::new(1 << 16).unwrap().with_threads(24).is_two_phase());
    assert!(!RealFft::new(1 << 17).unwrap().with_threads(24).is_two_phase());
    assert!(!RealFft::new(min).unwrap().with_threads(4).is_two_phase());
    assert!(ComplexFft::new(1 << 17).unwrap().with_threads(5).is_two_phase());
    assert!(!RealFft::new(min).unwrap().with_threads(5).is_two_phase());
    assert!(!RealFft::new(1 << 19).unwrap().with_threads(2).is_two_phase());
    assert_eq!(RealFft::new(1 << 19).unwrap().with_threads(3).threads(), 3);
    let plan = RealFft::new(min).unwrap().with_threads(6);
    assert_eq!(plan.threads(), 6);
    assert!(plan.is_two_phase());
    assert_eq!(RealFft::new(min).unwrap().with_threads(6).with_threads(0).threads(), 1);
    assert!(!RealFft::new(1 << 10).unwrap().with_threads_from(4, 1 << 10).is_two_phase());
    assert!(!RealFft::new(1 << 10).unwrap().with_threads_from(0, 0).is_two_phase());
}

/// At the length where `with_threads` acts, forward then inverse gives the input back, and
/// a sample of bins matches the direct sum.
#[test]
fn a_long_plan_on_threads_round_trips_and_matches_sampled_bins() {
    let n = 1 << 20;
    let x = signal(n);
    let plan = RealFft::new(n).unwrap().with_threads(4);
    assert_eq!(plan.threads(), 4);
    let mut y = vec![Complex::default(); n];
    plan.process_fwd(&x, &mut y, Scale::None).unwrap();
    let xc: Vec<Complex> = x.iter().map(|&v| Complex::new(v, 0.0)).collect();
    for k in [0, 1, 7, 1000, n / 2 - 1, n / 2, n / 2 + 3, n - 1] {
        assert_close(y[k], direct_bin(&xc, k, -1.0), n, &format!("bin {k}"));
    }
    let mut back = vec![0.0; n];
    plan.process_inv(&mut y, &mut back, Scale::Length).unwrap();
    let worst = back.iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(worst < 1e-12, "round trip error {worst}");
}
