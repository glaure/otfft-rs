//! AVX-512 stages (PLN-8, D154): one `__m512d` holds four `Complex` values. `Isa::Avx512` runs the
//! stages of `avx2::evex` (D153) and, where the stride gives four neighbouring butterflies, the stages
//! here, as the C++ library's AVX-512 backend runs its radix-8 and radix-16 kernels on 512-bit vectors
//! (C++ D95).
//!
//! Every function here is `unsafe` for one reason: it has target features, so the caller must have
//! checked `is_x86_feature_detected!` for them. `ComplexFft` does that once, in `Isa::is_available`, and
//! only a plan with `Isa::Avx512` calls into this module. The memory accesses are inside the slices: each
//! function asserts the length of its buffers on entry, and the index arithmetic stays under that length
//! (comment at each access).
//!
//! The arithmetic is the same additions and multiplications as the scalar stages, in the same order and
//! without fused multiply-add, so the result equals the scalar one bit for bit. AVX-512 has no
//! `addsub`: the complex multiplication adds the second product with the sign of its even (real) lanes
//! flipped, which is the subtraction of IEEE 754 (`x - y` is `x + (-y)`, signed zeros included).

use crate::Complex;
use std::arch::x86_64::*;

/// `a * w` for four complex values in `a` and the factor `w` (real and imaginary part broadcast in `wr`
/// and `wi`), with the products and the sum of `avx2::plain::mul`.
#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn mul(a: __m512d, wr: __m512d, wi: __m512d) -> __m512d {
    let swapped = _mm512_permute_pd::<0b0101_0101>(a); // [im, re] of each value
    // even lanes: re * wr - im * wi, odd lanes: im * wr + re * wi
    let even_neg = _mm512_setr_pd(-0.0, 0.0, -0.0, 0.0, -0.0, 0.0, -0.0, 0.0);
    _mm512_add_pd(_mm512_mul_pd(a, wr), _mm512_xor_pd(_mm512_mul_pd(swapped, wi), even_neg))
}

/// Multiplication by -i (forward) or +i (inverse): `(re, im)` to `(im, -re)` or `(-im, re)`.
#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn mul_j(z: __m512d, inverse: bool) -> __m512d {
    let swapped = _mm512_permute_pd::<0b0101_0101>(z);
    let sign = if inverse {
        _mm512_setr_pd(-0.0, 0.0, -0.0, 0.0, -0.0, 0.0, -0.0, 0.0)
    } else {
        _mm512_setr_pd(0.0, -0.0, 0.0, -0.0, 0.0, -0.0, 0.0, -0.0)
    };
    _mm512_xor_pd(swapped, sign)
}

#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn load(p: *const Complex) -> __m512d {
    // SAFETY: the callers pass a pointer to four `Complex` (64 bytes) inside a slice.
    unsafe { _mm512_loadu_pd(p as *const f64) }
}

#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn store(p: *mut Complex, v: __m512d) {
    // SAFETY: the callers pass a pointer to four `Complex` (64 bytes) inside a slice.
    unsafe { _mm512_storeu_pd(p as *mut f64, v) }
}

/// `z * k` in a stage that scales its outputs, `z` itself otherwise.
#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn scale_if<const SCALE: bool>(z: __m512d, k: __m512d) -> __m512d {
    if SCALE { _mm512_mul_pd(z, k) } else { z }
}

/// The 4-point DFT of `a, b, c, d` without twiddles, in the order of `avx2::plain::dft4`.
#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn dft4(a: __m512d, b: __m512d, c: __m512d, d: __m512d, inverse: bool) -> [__m512d; 4] {
    let apc = _mm512_add_pd(a, c);
    let amc = _mm512_sub_pd(a, c);
    let bpd = _mm512_add_pd(b, d);
    let jbmd = mul_j(_mm512_sub_pd(b, d), inverse);
    [_mm512_add_pd(apc, bpd), _mm512_add_pd(amc, jbmd), _mm512_sub_pd(apc, bpd), _mm512_sub_pd(amc, jbmd)]
}

/// The 8-point DFT of `u`, in the order of `avx2::plain::dft8`.
#[inline]
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
fn dft8(u: [__m512d; 8], inverse: bool) -> [__m512d; 8] {
    let r = _mm512_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
    let a: [__m512d; 4] = std::array::from_fn(|j| _mm512_add_pd(u[j], u[j + 4]));
    let d: [__m512d; 4] = std::array::from_fn(|j| _mm512_sub_pd(u[j], u[j + 4]));
    let b1 = _mm512_mul_pd(_mm512_add_pd(d[1], mul_j(d[1], inverse)), r);
    let b3 = _mm512_mul_pd(_mm512_sub_pd(mul_j(d[3], inverse), d[3]), r);
    let even = dft4(a[0], a[1], a[2], a[3], inverse);
    let odd = dft4(d[0], b1, mul_j(d[2], inverse), b3, inverse);
    [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
}

/// `avx2::plain::radix8_mid` with 512-bit vectors: the middle stages of `radix8_stage`, stride `s` at
/// least 4, for each `p` its eight twiddle factors once, then the butterflies `q` to `q + 3` in one
/// vector per input stream. Same arithmetic as the stage.
///
/// # Safety
/// The CPU must support AVX2 and the AVX-512 subsets F, DQ and VL.
#[target_feature(enable = "avx2,avx512f,avx512dq,avx512vl")]
pub(crate) unsafe fn radix8_mid<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    let kv = _mm512_set1_pd(k);
    let total = twiddle.len(); // the length of the plan
    assert!(s >= 4 && s.is_power_of_two() && n >= 8 && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let (step, span, m) = (total / n, total / 8, n / 8);
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let neg = _mm512_set1_pd(if inverse { -0.0 } else { 0.0 }); // the sign of the imaginary parts
    let tp = twiddle.as_ptr();
    for p in 0..m {
        let w: [(__m512d, __m512d); 8] = std::array::from_fn(|rr| {
            // SAFETY: `rr * p * step < 8 * m * step = total`, the asserted length of `twiddle`.
            let w = unsafe { &*tp.add(rr * p * step) };
            (_mm512_set1_pd(w.re), _mm512_xor_pd(_mm512_set1_pd(w.im), neg))
        });
        for q in (0..s).step_by(4) {
            let t = p * s + q; // the butterfly, `t + 3 < m * s = span` (`s` is a multiple of 4)
            // SAFETY: `j * span + t + 3 < 8 * span = total`, the asserted length of `src`.
            let a = dft8(std::array::from_fn(|j| unsafe { load(sp.add(j * span + t)) }), inverse);
            let out = q + s * 8 * p;
            for rr in 0..8 {
                let (wr, wi) = w[rr];
                // SAFETY: `out + s * rr + 3 < s * 8 * (p + 1) <= s * n = total`.
                unsafe { store(dp.add(out + s * rr), scale_if::<SCALE>(mul(a[rr], wr, wi), kv)) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Complex, Isa};

    fn signal(n: usize) -> Vec<Complex> {
        (0..n).map(|i| Complex::new((i as f64 * 0.37).sin() - 0.25, (i as f64 * 0.11).cos() * 1.5)).collect()
    }

    /// `radix8_mid` gives the bits of the AVX2 form (which has the scalar bits, `avx2::tests`) for every
    /// stride it takes, both directions, with and without a scale.
    #[test]
    fn radix8_mid_has_the_bits_of_the_avx2_stage() {
        if !Isa::Avx512.is_available() {
            return;
        }
        for log_total in 5..=12 {
            let total = 1usize << log_total;
            let twiddle: Vec<Complex> =
                (0..total).map(|k| Complex::expj(-2.0 * std::f64::consts::PI * k as f64 / total as f64)).collect();
            let src = signal(total);
            let mut s = 4;
            while 8 * s <= total {
                let n = total / s;
                for inverse in [false, true] {
                    let (mut want, mut got) = (vec![Complex::default(); total], vec![Complex::default(); total]);
                    // SAFETY: the CPU has AVX-512 (checked above), so also AVX2.
                    unsafe {
                        crate::avx2::plain::radix8_mid::<false>(&src, &mut want, &twiddle, n, s, inverse, 1.0);
                        super::radix8_mid::<false>(&src, &mut got, &twiddle, n, s, inverse, 1.0);
                    }
                    assert_eq!(got, want, "total {total} s {s} inverse {inverse}");
                    // SAFETY: as above.
                    unsafe {
                        crate::avx2::plain::radix8_mid::<true>(&src, &mut want, &twiddle, n, s, inverse, 0.125);
                        super::radix8_mid::<true>(&src, &mut got, &twiddle, n, s, inverse, 0.125);
                    }
                    assert_eq!(got, want, "scaled, total {total} s {s} inverse {inverse}");
                }
                s *= 2;
            }
        }
    }
}
