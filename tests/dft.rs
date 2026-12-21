//! The FFT against the direct DFT sum, round trips, scales and refused inputs.

use otfft_rs::{Isa, Complex, ComplexFft, Direction, Error, Kernel, Scale};
use std::f64::consts::PI;

/// The same deterministic signal as the C++ tests of the fork.
fn signal(n: usize) -> Vec<Complex> {
    (0..n)
        .map(|i| Complex::new(((i * 7) % 11) as f64 - 5.0, ((i * 5) % 13) as f64 - 6.0))
        .collect()
}

/// Direct DFT sum of one bin, `sign` -1 forward, +1 inverse, no scale.
fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len();
    let mut re = 0.0;
    let mut im = 0.0;
    for (j, v) in x.iter().enumerate() {
        let angle = sign * 2.0 * PI * ((j * k) % n) as f64 / n as f64;
        let w = Complex::expj(angle);
        let p = *v * w;
        re += p.re;
        im += p.im;
    }
    Complex::new(re, im)
}

fn max_diff(a: &[Complex], b: &[Complex]) -> f64 {
    a.iter().zip(b).map(|(p, q)| (*p - *q).abs()).fold(0.0, f64::max)
}

#[test]
fn forward_matches_the_direct_sum() {
    for log_n in 0..=11 {
        let n = 1usize << log_n;
        let input = signal(n);
        let mut x = input.clone();
        ComplexFft::new(n).unwrap().fwd0_alloc(&mut x);
        for (k, got) in x.iter().enumerate() {
            let want = direct_bin(&input, k, -1.0);
            assert!((*got - want).abs() < 1e-9 * n as f64, "n={n} k={k}: {got:?} vs {want:?}");
        }
    }
}

#[test]
fn inverse_matches_the_direct_sum() {
    for log_n in 0..=10 {
        let n = 1usize << log_n;
        let input = signal(n);
        let mut x = input.clone();
        ComplexFft::new(n).unwrap().inv_alloc(&mut x);
        for (k, got) in x.iter().enumerate() {
            let want = direct_bin(&input, k, 1.0);
            assert!((*got - want).abs() < 1e-9 * n as f64, "n={n} k={k}");
        }
    }
}

#[test]
fn fwd_then_inv_returns_the_signal() {
    for log_n in 0..=16 {
        let n = 1usize << log_n;
        let input = signal(n);
        let mut x = input.clone();
        let fft = ComplexFft::new(n).unwrap();
        fft.fwd_alloc(&mut x); // scaled by 1/N
        fft.inv_alloc(&mut x); // not scaled
        assert!(max_diff(&x, &input) < 1e-12 * (n as f64).max(1.0), "n={n}");
    }
}

#[test]
fn the_scales_are_those_of_the_cpp_library() {
    let n = 64;
    let input = signal(n);
    let fft = ComplexFft::new(n).unwrap();

    let mut base = input.clone();
    fft.fwd0_alloc(&mut base);

    for (name, scale, run) in [
        ("fwd", 1.0 / n as f64, ComplexFft::fwd_alloc as fn(&ComplexFft, &mut [Complex])),
        ("fwd0", 1.0, ComplexFft::fwd0_alloc),
        ("fwdu", 1.0 / (n as f64).sqrt(), ComplexFft::fwdu_alloc),
    ] {
        let mut x = input.clone();
        run(&fft, &mut x);
        let want: Vec<Complex> = base.iter().map(|v| Complex::new(v.re * scale, v.im * scale)).collect();
        assert!(max_diff(&x, &want) < 1e-12, "{name}");
    }

    let mut inv_base = input.clone();
    fft.inv_alloc(&mut inv_base);
    for (name, scale, run) in [
        ("inv", 1.0, ComplexFft::inv_alloc as fn(&ComplexFft, &mut [Complex])),
        ("invu", 1.0 / (n as f64).sqrt(), ComplexFft::invu_alloc),
        ("invn", 1.0 / n as f64, ComplexFft::invn_alloc),
    ] {
        let mut x = input.clone();
        run(&fft, &mut x);
        let want: Vec<Complex> = inv_base.iter().map(|v| Complex::new(v.re * scale, v.im * scale)).collect();
        assert!(max_diff(&x, &want) < 1e-12, "{name}");
    }
}

#[test]
fn one_scratch_buffer_serves_many_calls() {
    let n = 256;
    let fft = ComplexFft::new(n).unwrap();
    let mut scratch = vec![Complex::default(); fft.scratch_len()];
    let input = signal(n);
    let mut x = input.clone();
    for _ in 0..3 {
        fft.process(&mut x, &mut scratch, Direction::Forward, Scale::Length).unwrap();
        fft.process(&mut x, &mut scratch, Direction::Inverse, Scale::None).unwrap();
    }
    assert!(max_diff(&x, &input) < 1e-10);
}

#[test]
fn refuses_lengths_and_buffers_it_cannot_handle() {
    assert_eq!(ComplexFft::new(0).unwrap_err(), Error::UnsupportedLength(0));
    // every other length has a plan (mixed radix, Bluestein)
    assert!(ComplexFft::new(11).is_ok());
    let fft = ComplexFft::new(8).unwrap();
    let mut short = vec![Complex::default(); 4];
    let mut scratch = vec![Complex::default(); 8];
    assert_eq!(
        fft.process(&mut short, &mut scratch, Direction::Forward, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 8, got: 4 }
    );
    let mut x = vec![Complex::default(); 8];
    let mut small_scratch = vec![Complex::default(); 2];
    assert_eq!(
        fft.process(&mut x, &mut small_scratch, Direction::Forward, Scale::None).unwrap_err(),
        Error::WrongBufferLength { expected: 8, got: 2 }
    );
}

#[test]
fn a_pure_tone_lands_in_one_bin() {
    let n = 1024;
    let tone: Vec<Complex> = (0..n).map(|j| Complex::expj(2.0 * PI * 50.0 * j as f64 / n as f64)).collect();
    let mut x = tone;
    ComplexFft::new(n).unwrap().fwd_alloc(&mut x);
    for (k, v) in x.iter().enumerate() {
        let want = if k == 50 { 1.0 } else { 0.0 };
        assert!((v.abs() - want).abs() < 1e-9, "bin {k}");
    }
}

#[test]
fn a_plan_can_be_shared_between_threads() {
    fn needs_send_and_sync<T: Send + Sync>() {}
    needs_send_and_sync::<ComplexFft>();

    let fft = std::sync::Arc::new(ComplexFft::new(512).unwrap());
    let input = signal(512);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let fft = fft.clone();
            let input = input.clone();
            std::thread::spawn(move || {
                let mut x = input.clone();
                fft.fwd_alloc(&mut x);
                fft.inv_alloc(&mut x);
                max_diff(&x, &input)
            })
        })
        .collect();
    for h in handles {
        assert!(h.join().unwrap() < 1e-10);
    }
}

#[test]
fn a_refused_call_leaves_the_data_unchanged() {
    let fft = ComplexFft::new(8).unwrap();
    let input = signal(8);
    let mut x = input.clone();
    let mut small_scratch = vec![Complex::default(); 2];
    assert!(fft.process(&mut x, &mut small_scratch, Direction::Forward, Scale::Length).is_err());
    assert_eq!(x, input);
}

#[test]
fn complex_has_the_layout_of_the_cpp_complex_t() {
    assert_eq!(std::mem::size_of::<Complex>(), 16);
    assert_eq!(std::mem::align_of::<Complex>(), 8);
    let z = Complex::new(1.5, -2.5);
    let raw: [f64; 2] = unsafe { std::mem::transmute(z) };
    assert_eq!(raw, [1.5, -2.5]); // Re first, then Im
}

/// The remainders of log2(N) for every class: modulo 4 for the radix-16 class (radix-16 stages
/// only at 2^12, plus one radix-2 stage at 2^13, one radix-4 stage at 2^14, one radix-8 stage at
/// 2^15), modulo 3 for the radix-8 class, both parities for the radix-4 class. Both directions.
#[test]
fn large_lengths_of_every_log2_remainder_match_the_direct_sum() {
    for &kernel in Kernel::ALL {
        for n in [1usize << 12, 1 << 13, 1 << 14, 1 << 15] {
            let input = signal(n);
            for (fft_dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                let mut x = input.clone();
                let fft = ComplexFft::with_kernel(n, kernel).unwrap();
                let mut scratch = vec![Complex::default(); fft.scratch_len()];
                fft.process(&mut x, &mut scratch, fft_dir, Scale::None).unwrap();
                // a spread of bins, including the first, the last and the middle ones
                for k in [0, 1, 2, 3, 5, n / 4, n / 2 - 1, n / 2, n / 2 + 1, 3 * n / 4, n - 1] {
                    let want = direct_bin(&input, k, sign);
                    assert!(
                        (x[k] - want).abs() < 1e-9 * n as f64,
                        "{kernel:?} n={n} k={k} {fft_dir:?}"
                    );
                }
            }
        }
    }
}

/// Every algorithm class matches the direct sum in every bin, both directions, for the lengths 1
/// to 2^11 (all the last-stage cases of every class).
#[test]
fn every_kernel_matches_the_direct_sum() {
    for &kernel in Kernel::ALL {
        for log_n in 0..=11 {
            let n = 1usize << log_n;
            let input = signal(n);
            for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                let fft = ComplexFft::with_kernel(n, kernel).unwrap();
                assert_eq!(fft.kernel(), Some(kernel));
                let mut x = input.clone();
                let mut scratch = vec![Complex::default(); fft.scratch_len()];
                fft.process(&mut x, &mut scratch, dir, Scale::None).unwrap();
                for (k, got) in x.iter().enumerate() {
                    let want = direct_bin(&input, k, sign);
                    assert!(
                        (*got - want).abs() < 1e-9 * n as f64,
                        "{kernel:?} n={n} k={k} {dir:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn new_uses_the_default_kernel_and_with_kernel_refuses_bad_lengths() {
    for log_n in 0..=12 {
        let n = 1usize << log_n;
        assert_eq!(ComplexFft::new(n).unwrap().kernel(), Some(Kernel::default_for(n)));
    }
    for &kernel in Kernel::ALL {
        for n in [0, 3, 12, 1000] {
            assert_eq!(ComplexFft::with_kernel(n, kernel).unwrap_err(), Error::UnsupportedLength(n));
        }
    }
}

/// Every instruction set that this CPU has gives the result of the direct sum in every bin, for
/// every class, both directions, lengths 1 to 2^11 (the AVX2 stages need a stride of 2 or more,
/// so the short lengths cover the scalar fallback inside an AVX2 plan). `Avx2` has the same bits
/// as the scalar stages; `Avx2Fma` differs from them by rounding only (D24).
#[test]
fn every_isa_matches_the_direct_sum_and_the_scalar_bits() {
    for &kernel in Kernel::ALL {
        for &isa in Isa::ALL.iter().filter(|i| i.is_available()) {
            for log_n in 0..=11 {
                let n = 1usize << log_n;
                let input = signal(n);
                for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                    let run = |isa| {
                        let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
                        assert_eq!(fft.isa(), isa);
                        let mut x = input.clone();
                        let mut scratch = vec![Complex::default(); fft.scratch_len()];
                        fft.process(&mut x, &mut scratch, dir, Scale::None).unwrap();
                        x
                    };
                    let (x, scalar) = (run(isa), run(Isa::Scalar));
                    if isa == Isa::Avx2Fma {
                        // a fused multiply-add rounds once where the scalar stages round twice
                        let largest = scalar.iter().map(|v| v.abs()).fold(1.0, f64::max);
                        assert!(
                            max_diff(&x, &scalar) < 1e-13 * largest,
                            "{kernel:?} {isa:?} n={n} {dir:?}: differs from the scalar stages"
                        );
                    } else {
                        assert_eq!(x, scalar, "{kernel:?} {isa:?} n={n} {dir:?}: not the scalar bits");
                    }
                    for (k, got) in x.iter().enumerate() {
                        let want = direct_bin(&input, k, sign);
                        assert!(
                            (*got - want).abs() < 1e-9 * n as f64,
                            "{kernel:?} {isa:?} n={n} k={k} {dir:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn an_unavailable_isa_is_refused_and_detect_is_available() {
    assert!(Isa::Scalar.is_available());
    assert!(Isa::detect().is_available());
    for &isa in Isa::ALL {
        let plan = ComplexFft::with_kernel_isa(64, Kernel::Dif4, isa);
        if isa.is_available() {
            assert_eq!(plan.unwrap().isa(), isa);
        } else {
            assert_eq!(plan.unwrap_err(), Error::IsaUnavailable(isa));
        }
    }
    assert_eq!(ComplexFft::new(64).unwrap().isa(), Isa::detect());
}

/// The scale is applied in the last stage of the transform: for every class and instruction set,
/// both directions and lengths 1 to 2^11 (every kind of last stage), the scaled result has the
/// bits of the unscaled one (checked against the direct sum above) times the factor.
#[test]
fn a_scaled_transform_has_the_bits_of_the_unscaled_one_times_the_factor() {
    for &kernel in Kernel::ALL {
        for &isa in Isa::ALL.iter().filter(|i| i.is_available()) {
            for log_n in 0..=11 {
                let n = 1usize << log_n;
                let input = signal(n);
                let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
                let mut scratch = vec![Complex::default(); fft.scratch_len()];
                for dir in [Direction::Forward, Direction::Inverse] {
                    let mut run = |scale| {
                        let mut x = input.clone();
                        fft.process(&mut x, &mut scratch, dir, scale).unwrap();
                        x
                    };
                    let unscaled = run(Scale::None);
                    for (scale, k) in [(Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())] {
                        let want: Vec<Complex> =
                            unscaled.iter().map(|v| Complex::new(v.re * k, v.im * k)).collect();
                        assert_eq!(run(scale), want, "{kernel:?} {isa:?} n={n} {dir:?} {scale:?}");
                    }
                }
            }
        }
    }
}

/// D119, D120: above `2^16` a `Dif8` or `Dif16` plan with AVX2 has no table for its first stage and builds the
/// twiddle factors from the plan's table; both directions give the scalar bits and match the direct sum at
/// sampled bins.
#[test]
fn dif8_and_dif16_above_the_first_stage_table_match_the_direct_sum() {
    if !Isa::Avx2.is_available() {
        return;
    }
    let n = 1usize << 17;
    let input = signal(n);
    for (kernel, (dir, sign)) in [Kernel::Dif8, Kernel::Dif16].into_iter().flat_map(|k| [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)].map(|d| (k, d))) {
        let run = |isa| {
            let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
            let mut x = input.clone();
            let mut scratch = vec![Complex::default(); fft.scratch_len()];
            fft.process(&mut x, &mut scratch, dir, Scale::None).unwrap();
            x
        };
        let x = run(Isa::Avx2);
        assert_eq!(x, run(Isa::Scalar), "{kernel:?} {dir:?}: not the scalar bits");
        for k in (0..n).step_by(n / 16 + 7) {
            assert!((x[k] - direct_bin(&input, k, sign)).abs() < 1e-9 * n as f64, "{kernel:?} k={k} {dir:?}");
        }
    }
}

/// The default class (D23, D40, D119, D120): `Dif4` with AVX2 or SSE2 up to 2^19, `Dif8` otherwise, and with
/// AVX2 `Dif8` at 2^6 and 2^9 and `Dif16` at 2^7; `new` plans with it.
/// D145: with AVX2, `new` plans 2^15 with `Dif8`, while `Kernel::default_for_isa` (the class of the plans
/// held by other plans, such as the half plan of `RealFft`) stays `Dif4`; the plan matches the direct sum.
#[test]
fn new_takes_dif8_at_2_15_with_avx2() {
    let n = 1 << 15;
    let plan = ComplexFft::new(n).unwrap();
    let avx2 = matches!(plan.isa(), Isa::Avx2 | Isa::Avx2Fma);
    assert_eq!(plan.kernel(), Some(if avx2 { Kernel::Dif8 } else { Kernel::default_for_isa(n, plan.isa()) }));
    assert_eq!(Kernel::default_for_isa(n, Isa::Avx2), Kernel::Dif4);
    let input = signal(n);
    for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
        let mut x = input.clone();
        let mut scratch = vec![Complex::default(); plan.scratch_len()];
        plan.process(&mut x, &mut scratch, dir, Scale::None).unwrap();
        for bin in [0, 1, 7, n / 3, n / 2, n - 1] {
            let want = direct_bin(&input, bin, sign);
            assert!((x[bin] - want).abs() < 1e-9 * n as f64, "bin {bin} {dir:?}");
        }
    }
}

#[test]
fn the_default_class_depends_on_the_instruction_set_and_the_length() {
    for log_n in 0..=24 {
        let n = 1usize << log_n;
        assert_eq!(Kernel::default_for_isa(n, Isa::Scalar), Kernel::Dif8, "scalar n={n}");
        let avx2 = match log_n {
            7 => Kernel::Dif16,
            6 | 9 => Kernel::Dif8,
            0..=19 => Kernel::Dif4,
            _ => Kernel::Dif8,
        };
        assert_eq!(Kernel::default_for_isa(n, Isa::Sse2), if log_n <= 19 { Kernel::Dif4 } else { Kernel::Dif8 }, "sse2 n={n}");
        assert_eq!(Kernel::default_for_isa(n, Isa::Avx2), avx2, "avx2 n={n}");
        assert_eq!(Kernel::default_for_isa(n, Isa::Avx2Fma), avx2, "avx2fma n={n}");
        let avx512 = if log_n >= 6 && log_n != 7 { Kernel::Dif8 } else { avx2 };
        assert_eq!(Kernel::default_for_isa(n, Isa::Avx512), avx512, "avx512 n={n}");
    }
    for log_n in 0..=12 {
        let n = 1usize << log_n;
        let plan = ComplexFft::new(n).unwrap();
        assert_eq!(plan.kernel(), Some(Kernel::default_for_isa(n, plan.isa())));
        assert_eq!(plan.isa(), Isa::detect());
    }
}

/// The fused build is fused (D24): it does not give the bits of the plain AVX2 build at every
/// length, which it would if its complex multiplication were the same two products and sum. And
/// `Isa::detect` never returns it, so `new` keeps the bits of the scalar stages.
#[test]
fn avx2_fma_is_a_different_instruction_set_that_detect_does_not_choose() {
    assert_ne!(Isa::detect(), Isa::Avx2Fma);
    if !Isa::Avx2Fma.is_available() {
        return;
    }
    for &kernel in &[Kernel::Dif4, Kernel::Dif8, Kernel::Dif16] {
        let differs = (4..=10).any(|log_n| {
            let n = 1usize << log_n;
            let run = |isa| {
                let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
                let mut x = signal(n);
                let mut scratch = vec![Complex::default(); n];
                fft.process(&mut x, &mut scratch, Direction::Forward, Scale::None).unwrap();
                x
            };
            run(Isa::Avx2) != run(Isa::Avx2Fma)
        });
        assert!(differs, "{kernel:?}: Avx2Fma gives the bits of Avx2 at every length");
    }
}

/// `Sse2` is part of the x86-64 baseline, so a plan with it exists there; `detect` chooses it only
/// when AVX2 is missing (D40; the choice itself is tested in the library), and `Kernel::has_sse2`
/// says which classes have SSE2 stages.
#[test]
fn sse2_is_available_on_x86_64_and_detect_chooses_it_only_without_avx2() {
    assert_eq!(Isa::Sse2.is_available(), cfg!(target_arch = "x86_64"));
    assert_eq!(Isa::detect() == Isa::Sse2, Isa::Sse2.is_available() && !Isa::Avx2.is_available());
    assert_eq!(Isa::detect() == Isa::Scalar, !Isa::Sse2.is_available() && !Isa::Avx2.is_available());
    assert!(Kernel::Dif4.has_sse2());
    assert!(Kernel::Dif8.has_sse2());
    assert!(Kernel::Dif16.has_sse2());
    assert!(Kernel::Dit4.has_sse2());
    assert!(Kernel::Dit8.has_sse2());
    assert!(Kernel::ALL.iter().all(|k| k.has_sse2()));
}

/// `Avx512` (D153) needs AVX2 and the AVX-512 subsets F, DQ and VL, exists on x86-64 only, and
/// `detect` chooses it wherever it is available (D155); its bits are tested with the other sets above.
#[test]
fn avx512_needs_avx2_and_detect_chooses_it_where_available() {
    if Isa::Avx512.is_available() {
        assert!(Isa::Avx2.is_available());
    }
    assert!(!Isa::Avx512.is_available() || cfg!(target_arch = "x86_64"));
    assert_eq!(Isa::detect() == Isa::Avx512, Isa::Avx512.is_available());
    if Isa::Avx512.is_available() {
        assert_eq!(ComplexFft::new(1 << 12).unwrap().isa(), Isa::Avx512);
        assert_eq!(otfft_rs::RealFft::new(1 << 12).unwrap().isa(), Isa::Avx512);
    }
}

/// `Avx512` from 2^12 to 2^20, every class, both directions, plain and as the two-phase transform on 1 and 3
/// threads: the bits of `Avx2` in the same plan (which has the scalar bits, tests above), and the direct sum at
/// sampled bins. Covers the stages of `avx2::evex` that the short lengths of the tests above do not reach
/// (strides of 4 and more in the radix-8 and radix-16 stages, plans without a first-stage table).
#[test]
fn avx512_has_the_avx2_bits_and_the_direct_sum_at_long_lengths() {
    if !Isa::Avx512.is_available() {
        return;
    }
    for log_n in [12, 15, 17, 20] {
        let n = 1usize << log_n;
        let input = signal(n);
        for &kernel in Kernel::ALL {
            for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                for threads in [0, 1, 3] {
                    let run = |isa| {
                        let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap().with_threads_from(threads, 0);
                        let mut x = input.clone();
                        let mut scratch = vec![Complex::default(); fft.scratch_len()];
                        fft.process(&mut x, &mut scratch, dir, Scale::None).unwrap();
                        x
                    };
                    let x = run(Isa::Avx512);
                    assert_eq!(x, run(Isa::Avx2), "{kernel:?} n={n} {dir:?} threads={threads}: not the AVX2 bits");
                    for k in (0..n).step_by(n / 8 + 5) {
                        let want = direct_bin(&input, k, sign);
                        assert!((x[k] - want).abs() < 1e-9 * n as f64, "{kernel:?} n={n} k={k} {dir:?} threads={threads}");
                    }
                }
            }
        }
    }
}

/// `Neon` is part of the AArch64 baseline, so a plan with it exists there and on no other
/// architecture; `detect` does not choose it (D34), and `Kernel::has_neon` says which classes have
/// NEON stages.
#[test]
fn neon_is_available_on_aarch64_and_detect_does_not_choose_it() {
    assert_eq!(Isa::Neon.is_available(), cfg!(target_arch = "aarch64"));
    assert_ne!(Isa::detect(), Isa::Neon);
    assert!(Kernel::Dif4.has_neon());
    assert!(Kernel::ALL.iter().all(|k| k.has_neon()));
}

/// D124: from `SCRATCH_PAD_MIN` on, `scratch_len()` has `SCRATCH_PAD` extra values; every placement of
/// such a buffer, and a buffer of exactly `len()` as before, gives the same bits, which match the direct
/// sum; another length is refused, naming `scratch_len()`.
#[test]
fn a_padded_scratch_gives_the_same_bits_wherever_it_lies() {
    assert_eq!(ComplexFft::new(ComplexFft::SCRATCH_PAD_MIN / 2).unwrap().scratch_len(), ComplexFft::SCRATCH_PAD_MIN / 2);
    for &kernel in &[Kernel::Dif4, Kernel::Dif8, Kernel::Dif16] {
        for n in [1usize << 11, 1 << 12, 1 << 13] {
            let fft = ComplexFft::with_kernel(n, kernel).unwrap();
            assert_eq!(fft.scratch_len(), n + ComplexFft::SCRATCH_PAD);
            let input = signal(n);
            for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                let mut plain = input.clone();
                fft.process(&mut plain, &mut vec![Complex::default(); n], dir, Scale::None).unwrap();
                for k in [0, 1, 7, n / 2, n - 1] {
                    assert!((plain[k] - direct_bin(&input, k, sign)).abs() < 1e-9 * n as f64, "{kernel:?} n={n} k={k}");
                }
                // a larger allocation, so that the scratch starts at many distances from the data
                let mut big = vec![Complex::default(); fft.scratch_len() + 256];
                for start in (0..256).step_by(8) {
                    let mut x = input.clone();
                    let len = fft.scratch_len();
                    fft.process(&mut x, &mut big[start..start + len], dir, Scale::None).unwrap();
                    assert_eq!(x, plain, "{kernel:?} n={n} start={start} {dir:?}");
                }
            }
            let mut x = input.clone();
            assert_eq!(
                fft.process(&mut x, &mut vec![Complex::default(); n + 1], Direction::Forward, Scale::None),
                Err(Error::WrongBufferLength { expected: n + ComplexFft::SCRATCH_PAD, got: n + 1 })
            );
        }
    }
}

/// D136: the last stage of a `Dif` class runs in place in the data where the stage count is odd (the
/// radix-2 stage, and with AVX2 the radix-4 and radix-8 last stages); at 2^12 to 2^15, scaled and not,
/// with a work space of `len()` and of `scratch_len()` values, the result keeps the scalar bits (whose
/// radix-4 and radix-8 last stages still write into the work space and copy back) and matches the direct
/// sum at sampled bins.
/// D140: with AVX2 the radix-2 last stage of a `Dif4` plan of odd `log2(N)` runs in vectors, into the
/// work space (an even stage count) or in place (an odd one), and keeps the bits of the scalar stage.
#[test]
fn the_avx2_radix2_last_stage_keeps_the_scalar_bits() {
    for &isa in Isa::ALL.iter().filter(|i| i.is_available() && **i != Isa::Avx2Fma) {
        for log_n in (3..=17).step_by(2) {
            let n = 1usize << log_n;
            let input = signal(n);
            for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                for scale in [Scale::None, Scale::Length, Scale::Unitary] {
                    let run = |isa| {
                        let fft = ComplexFft::with_kernel_isa(n, Kernel::Dif4, isa).unwrap();
                        let mut x = input.clone();
                        let mut scratch = vec![Complex::default(); fft.scratch_len()];
                        fft.process(&mut x, &mut scratch, dir, scale).unwrap();
                        x
                    };
                    let scalar = run(Isa::Scalar);
                    assert_eq!(run(isa), scalar, "{isa:?} n={n} {dir:?} {scale:?}");
                    let k = match scale {
                        Scale::None => 1.0,
                        Scale::Length => 1.0 / n as f64,
                        Scale::Unitary => 1.0 / (n as f64).sqrt(),
                    };
                    for bin in [0, 1, n / 3, n / 2, n - 1] {
                        let want = direct_bin(&input, bin, sign);
                        let want = Complex::new(want.re * k, want.im * k);
                        assert!((scalar[bin] - want).abs() < 1e-9 * n as f64 * k, "n={n} bin {bin} {dir:?} {scale:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_last_stage_in_place_keeps_the_scalar_bits() {
    for kernel in [Kernel::Dif4, Kernel::Dif8, Kernel::Dif16] {
        for &isa in Isa::ALL.iter().filter(|i| i.is_available() && **i != Isa::Avx2Fma) {
            for log_n in 12..=15 {
                let n = 1usize << log_n;
                let input = signal(n);
                for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                    for scale in [Scale::None, Scale::Length] {
                        let run = |isa, work: usize| {
                            let fft = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
                            let mut x = input.clone();
                            let mut scratch = vec![Complex::default(); if work == 0 { fft.len() } else { fft.scratch_len() }];
                            fft.process(&mut x, &mut scratch, dir, scale).unwrap();
                            x
                        };
                        let scalar = run(Isa::Scalar, 0);
                        for work in [0, 1] {
                            assert_eq!(run(isa, work), scalar, "{kernel:?} {isa:?} n={n} {dir:?} {scale:?} work {work}");
                        }
                        let k = if scale == Scale::Length { 1.0 / n as f64 } else { 1.0 };
                        for bin in [0, 1, 7, n / 3, n / 2, n - 1] {
                            let want = direct_bin(&input, bin, sign);
                            let want = Complex::new(want.re * k, want.im * k);
                            assert!((scalar[bin] - want).abs() < 1e-9 * n as f64 * k, "{kernel:?} n={n} bin {bin} {dir:?}");
                        }
                    }
                }
            }
        }
    }
}

/// D138: with AVX2 stages, `new(64)` and `new(128)` run their two stages in one function where their class
/// has one (`dif8_64` for `Dif8` at 64, `dif16_128` for `Dif16` at 128); the result has the bits of the plan of
/// the same class from `with_kernel_isa`, which runs the stages one by one, in both directions, scaled and not,
/// and matches the direct sum in every bin. (Only `new` takes the one-function path, with the set
/// `Isa::detect()` chooses; on a CPU without AVX2 the test checks nothing.)
#[test]
fn new_64_and_128_keep_the_bits_of_their_class() {
    let isa = Isa::detect();
    if !matches!(isa, Isa::Avx2 | Isa::Avx512) {
        return;
    }
    for n in [64, 128] {
        let kernel = ComplexFft::new(n).unwrap().kernel().unwrap();
        let input = signal(n);
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            for scale in [Scale::None, Scale::Length, Scale::Unitary] {
                let run = |fft: ComplexFft| {
                    let mut x = input.clone();
                    let mut scratch = vec![Complex::default(); fft.scratch_len()];
                    fft.process(&mut x, &mut scratch, dir, scale).unwrap();
                    x
                };
                let plan = ComplexFft::new(n).unwrap();
                assert_eq!((plan.kernel(), plan.isa()), (Some(kernel), isa));
                let got = run(plan);
                assert_eq!(got, run(ComplexFft::with_kernel_isa(n, kernel, isa).unwrap()), "n={n} {dir:?} {scale:?}");
                let k = match scale {
                    Scale::None => 1.0,
                    Scale::Length => 1.0 / n as f64,
                    Scale::Unitary => 1.0 / (n as f64).sqrt(),
                };
                for (bin, v) in got.iter().enumerate() {
                    let want = direct_bin(&input, bin, sign);
                    assert!((*v - Complex::new(want.re * k, want.im * k)).abs() < 1e-9 * n as f64 * k, "n={n} bin {bin}");
                }
            }
        }
    }
}
