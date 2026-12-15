//! SSE2 stages (README step 6, D28). One `__m128d` holds one `Complex`, so a stage needs no special
//! case for the stride: every butterfly is one vector per value, also with `s = 1`.
//!
//! SSE2 is part of the x86-64 baseline; `Isa::Sse2` still checks it at run time like the other
//! sets, so the code has one rule: a function with a target feature is called only by a plan
//! whose `Isa` found that feature.
//!
//! The arithmetic is the same additions and multiplications as the scalar stages, in the same
//! order and without fused multiply-add, so the result equals the scalar one bit for bit. The
//! complex multiplication has no `addsub` (that is SSE3): the sign of the second product is
//! folded into the factor, `re * wr + im * (-wi)` is `re * wr - im * wi` exactly.

use crate::Complex;
use std::arch::x86_64::*;

/// `a * w`, with `w` given as `wr = [w.re, w.re]` and `wi = [-w.im, w.im]`.
#[inline]
#[target_feature(enable = "sse2")]
fn mul(a: __m128d, wr: __m128d, wi: __m128d) -> __m128d {
    let swapped = _mm_shuffle_pd::<0b01>(a, a); // [im, re]
    // low: re * wr + im * (-wi), high: im * wr + re * wi
    _mm_add_pd(_mm_mul_pd(a, wr), _mm_mul_pd(swapped, wi))
}

/// The factor `w` (conjugated for the inverse) as the pair that `mul` takes.
#[inline]
#[target_feature(enable = "sse2")]
fn factor(w: Complex, inverse: bool) -> (__m128d, __m128d) {
    let w = if inverse { w.conj() } else { w };
    (_mm_set1_pd(w.re), _mm_set_pd(w.im, -w.im))
}

/// Multiplication by -i (forward) or +i (inverse): `(re, im)` to `(im, -re)` or `(-im, re)`.
#[inline]
#[target_feature(enable = "sse2")]
fn mul_j(z: __m128d, inverse: bool) -> __m128d {
    let swapped = _mm_shuffle_pd::<0b01>(z, z);
    let sign = if inverse { _mm_set_pd(0.0, -0.0) } else { _mm_set_pd(-0.0, 0.0) };
    _mm_xor_pd(swapped, sign)
}

#[inline]
#[target_feature(enable = "sse2")]
fn load(p: *const Complex) -> __m128d {
    // SAFETY: the callers pass a pointer to one `Complex` (16 bytes) inside a slice.
    unsafe { _mm_loadu_pd(p as *const f64) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn store(p: *mut Complex, v: __m128d) {
    // SAFETY: the callers pass a pointer to one `Complex` (16 bytes) inside a slice.
    unsafe { _mm_storeu_pd(p as *mut f64, v) }
}

/// The 4-point DFT of `a, b, c, d` without twiddles, in the order of the scalar `radix4_stage`.
#[inline]
#[target_feature(enable = "sse2")]
fn dft4(a: __m128d, b: __m128d, c: __m128d, d: __m128d, inverse: bool) -> [__m128d; 4] {
    let apc = _mm_add_pd(a, c);
    let amc = _mm_sub_pd(a, c);
    let bpd = _mm_add_pd(b, d);
    let jbmd = mul_j(_mm_sub_pd(b, d), inverse);
    [_mm_add_pd(apc, bpd), _mm_add_pd(amc, jbmd), _mm_sub_pd(apc, bpd), _mm_sub_pd(amc, jbmd)]
}

/// The SSE2 form of `ComplexFft::radix4_stage`: current length `n` (at least 8), stride `s`, both
/// powers of two. `twiddle` is the table of the plan (`n * s` entries).
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn radix4_stage(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
) {
    let total = n * s; // the length of the plan
    assert!(n >= 8 && n.is_power_of_two() && s.is_power_of_two() && twiddle.len() == total);
    assert!(src.len() >= total && dst.len() >= total);
    let m = n / 4;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let plan_step = total / n; // twiddle index of `exp(-2 pi i / n)`
    for p in 0..m {
        let (w1r, w1i) = factor(twiddle[p * plan_step], inverse);
        let (w2r, w2i) = factor(twiddle[2 * p * plan_step], inverse);
        let (w3r, w3i) = factor(twiddle[3 * p * plan_step], inverse);
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `p + 3 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let a = load(sp.add(q + s * p));
                let b = load(sp.add(q + s * (p + m)));
                let c = load(sp.add(q + s * (p + 2 * m)));
                let d = load(sp.add(q + s * (p + 3 * m)));
                let [o0, o1, o2, o3] = dft4(a, b, c, d, inverse);
                store(dp.add(q + s * (4 * p)), o0);
                store(dp.add(q + s * (4 * p + 1)), mul(o1, w1r, w1i));
                store(dp.add(q + s * (4 * p + 2)), mul(o2, w2r, w2i));
                store(dp.add(q + s * (4 * p + 3)), mul(o3, w3r, w3i));
            }
        }
    }
}

/// The SSE2 form of `ComplexFft::radix4_last`: the radix-4 stage with `n = 4` (all twiddle
/// factors 1), `s` a power of two, with the scale `k` applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn radix4_last<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    s: usize,
    inverse: bool,
    k: f64,
) {
    assert!(s >= 1 && src.len() >= 4 * s && dst.len() >= 4 * s);
    let kv = _mm_set1_pd(k);
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for q in 0..s {
        // SAFETY: `q < s`, so every index is below `4 * s`, the asserted length.
        unsafe {
            let o = dft4(load(sp.add(q)), load(sp.add(q + s)), load(sp.add(q + 2 * s)), load(sp.add(q + 3 * s)), inverse);
            for (j, v) in o.into_iter().enumerate() {
                store(dp.add(q + j * s), if SCALE { _mm_mul_pd(v, kv) } else { v });
            }
        }
    }
}

/// The SSE2 form of `ComplexFft::radix8_stage`: current length `n` (at least 8), stride `s`, both
/// powers of two, `twiddle` the table of the plan (`n * s` entries). Same tiles as the scalar
/// stage (the eight input streams are `total / 8` apart, a power of two, so they share cache
/// sets): a tile of `TILE` butterflies is read stream by stream, then written butterfly by
/// butterfly. The scale `k` is applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn radix8_stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    const TILE: usize = 8;
    let total = twiddle.len(); // the length of the plan
    assert!(s.is_power_of_two() && n >= 8 && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let kv = _mm_set1_pd(k);
    let step = total / n;
    let span = total / 8; // distance of the input streams, and number of butterflies
    let shift = s.trailing_zeros();
    let len = TILE.min(span); // a power of two, so it divides `span`
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let r = _mm_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
    let zero = _mm_setzero_pd();
    let mut a = [[zero; TILE]; 4];
    let mut b = [[zero; TILE]; 4];
    for t0 in (0..span).step_by(len) {
        for j in 0..4 {
            for u in 0..len {
                // Indices are below `8 * span = total`: `t0 + u < span`, `j + 4 < 8`.
                // SAFETY: in bounds by the assertion on the lengths, see above.
                let (x, y) = unsafe { (load(sp.add(j * span + t0 + u)), load(sp.add((j + 4) * span + t0 + u))) };
                let d = _mm_sub_pd(x, y);
                a[j][u] = _mm_add_pd(x, y);
                // times exp(-+2 pi i j / 8): 1, (1 -+ i)/sqrt 2, -+i, (-1 -+ i)/sqrt 2
                b[j][u] = match j {
                    0 => d,
                    1 => _mm_mul_pd(_mm_add_pd(d, mul_j(d, inverse)), r),
                    2 => mul_j(d, inverse),
                    _ => _mm_mul_pd(_mm_sub_pd(mul_j(d, inverse), d), r),
                };
            }
        }
        for u in 0..len {
            let t = t0 + u;
            let (p, q) = (t >> shift, t & (s - 1));
            let [e0, e1, e2, e3] = dft4(a[0][u], a[1][u], a[2][u], a[3][u], inverse);
            let [o0, o1, o2, o3] = dft4(b[0][u], b[1][u], b[2][u], b[3][u], inverse);
            let out = q + s * 8 * p;
            for (rr, v) in [(0, e0), (1, o0), (2, e1), (3, o1), (4, e2), (5, o2), (6, e3), (7, o3)] {
                let (wr, wi) = factor(twiddle[rr * p * step], inverse);
                let v = mul(v, wr, wi);
                // SAFETY: `out + s * rr < s * 8 * (p + 1) <= s * n = total`.
                unsafe { store(dp.add(out + s * rr), if SCALE { _mm_mul_pd(v, kv) } else { v }) };
            }
        }
    }
}
