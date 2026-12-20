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

/// The 8-point DFT of `u`, in the order of the `dft8` closure of the scalar `radix16_stage`.
#[inline]
#[target_feature(enable = "sse2")]
fn dft8(u: [__m128d; 8], inverse: bool) -> [__m128d; 8] {
    let r = _mm_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
    let a: [__m128d; 4] = std::array::from_fn(|j| _mm_add_pd(u[j], u[j + 4]));
    let d: [__m128d; 4] = std::array::from_fn(|j| _mm_sub_pd(u[j], u[j + 4]));
    let b1 = _mm_mul_pd(_mm_add_pd(d[1], mul_j(d[1], inverse)), r);
    let b3 = _mm_mul_pd(_mm_sub_pd(mul_j(d[3], inverse), d[3]), r);
    let even = dft4(a[0], a[1], a[2], a[3], inverse);
    let odd = dft4(d[0], b1, mul_j(d[2], inverse), b3, inverse);
    [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
}

/// The SSE2 form of `ComplexFft::radix16_stage`: current length `n` (at least 16), stride `s`,
/// both powers of two, `twiddle` the table of the plan (`n * s` entries). Same tiles as the scalar
/// stage. The scale `k` is applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn radix16_stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    const TILE: usize = 8;
    const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
    const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
    let total = twiddle.len(); // the length of the plan
    assert!(s.is_power_of_two() && n >= 16 && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let kv = _mm_set1_pd(k);
    let step = total / n;
    let span = total / 16; // distance of the input streams, and number of butterflies
    let shift = s.trailing_zeros();
    let len = TILE.min(span); // a power of two, so it divides `span`
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let r = _mm_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
    let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
    // multiplication by `cr + i * sg * ci`
    let mc = |z: __m128d, cr: f64, ci: f64| {
        let (wr, wi) = factor(Complex::new(cr, sg * ci), false);
        mul(z, wr, wi)
    };
    let zero = _mm_setzero_pd();
    let mut a = [[zero; TILE]; 8];
    let mut b = [[zero; TILE]; 8];
    for t0 in (0..span).step_by(len) {
        for j in 0..8 {
            for u in 0..len {
                // Indices are below `16 * span = total`: `t0 + u < span`, `j + 8 < 16`.
                // SAFETY: in bounds by the assertion on the lengths, see above.
                let (x, y) = unsafe { (load(sp.add(j * span + t0 + u)), load(sp.add((j + 8) * span + t0 + u))) };
                let d = _mm_sub_pd(x, y);
                a[j][u] = _mm_add_pd(x, y);
                // times exp(-+2 pi i j / 16)
                b[j][u] = match j {
                    0 => d,
                    1 => mc(d, C1, S1),
                    2 => _mm_mul_pd(_mm_add_pd(d, mul_j(d, inverse)), r),
                    3 => mc(d, S1, C1),
                    4 => mul_j(d, inverse),
                    5 => mc(d, -S1, C1),
                    6 => _mm_mul_pd(_mm_sub_pd(mul_j(d, inverse), d), r),
                    _ => mc(d, -C1, S1),
                };
            }
        }
        for u in 0..len {
            let t = t0 + u;
            let (p, q) = (t >> shift, t & (s - 1));
            let even = dft8(std::array::from_fn(|j| a[j][u]), inverse);
            let odd = dft8(std::array::from_fn(|j| b[j][u]), inverse);
            let out = q + s * 16 * p;
            for i in 0..8 {
                for (rr, v) in [(2 * i, even[i]), (2 * i + 1, odd[i])] {
                    let (wr, wi) = factor(twiddle[rr * p * step], inverse);
                    let v = mul(v, wr, wi);
                    // SAFETY: `out + s * rr < s * 16 * (p + 1) <= s * n = total`.
                    unsafe { store(dp.add(out + s * rr), if SCALE { _mm_mul_pd(v, kv) } else { v }) };
                }
            }
        }
    }
}

/// The SSE2 form of `ComplexFft::dit4_stage` (decimation in time): current length `n` (at least
/// 8), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 4-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn dit4_stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    let total = twiddle.len(); // the length of the plan
    assert!(n >= 8 && n.is_power_of_two() && s.is_power_of_two() && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let kv = _mm_set1_pd(k);
    let m = n / 4;
    let step = total / n;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for p in 0..m {
        let (w1r, w1i) = factor(twiddle[p * step], inverse);
        let (w2r, w2i) = factor(twiddle[2 * p * step], inverse);
        let (w3r, w3i) = factor(twiddle[3 * p * step], inverse);
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `4 * p + 3 < n`, `p + 3 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let a = load(sp.add(q + s * (4 * p)));
                let b = mul(load(sp.add(q + s * (4 * p + 1))), w1r, w1i);
                let c = mul(load(sp.add(q + s * (4 * p + 2))), w2r, w2i);
                let d = mul(load(sp.add(q + s * (4 * p + 3))), w3r, w3i);
                let o = dft4(a, b, c, d, inverse);
                for (j, v) in o.into_iter().enumerate() {
                    store(dp.add(q + s * (p + j * m)), if SCALE { _mm_mul_pd(v, kv) } else { v });
                }
            }
        }
    }
}

/// The SSE2 form of `ComplexFft::dit8_stage` (decimation in time): current length `n` (at least
/// 8), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 8-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn dit8_stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    let total = twiddle.len(); // the length of the plan
    assert!(n >= 8 && n.is_power_of_two() && s.is_power_of_two() && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let kv = _mm_set1_pd(k);
    let m = n / 8;
    let step = total / n;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for p in 0..m {
        let tw: [(__m128d, __m128d); 8] = std::array::from_fn(|j| factor(twiddle[j * p * step], inverse));
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `8 * p + 7 < n`, `p + 7 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let u: [__m128d; 8] = std::array::from_fn(|j| mul(load(sp.add(q + s * (8 * p + j))), tw[j].0, tw[j].1));
                for (r, v) in dft8(u, inverse).into_iter().enumerate() {
                    store(dp.add(q + s * (p + r * m)), if SCALE { _mm_mul_pd(v, kv) } else { v });
                }
            }
        }
    }
}

/// The 16-point DFT of `u`, in the order of the scalar `dit16_stage`: two 8-point DFTs, of the
/// sums `u[j] + u[j + 8]` and of the differences times `exp(-+2 pi i j / 16)`.
#[inline]
#[target_feature(enable = "sse2")]
fn dft16(u: [__m128d; 16], inverse: bool) -> [__m128d; 16] {
    const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
    const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
    let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
    let r = _mm_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
    // multiplication by `cr + i * sg * ci`
    let mc = |z: __m128d, cr: f64, ci: f64| {
        let (wr, wi) = factor(Complex::new(cr, sg * ci), false);
        mul(z, wr, wi)
    };
    let a: [__m128d; 8] = std::array::from_fn(|j| _mm_add_pd(u[j], u[j + 8]));
    let b: [__m128d; 8] = std::array::from_fn(|j| {
        let d = _mm_sub_pd(u[j], u[j + 8]);
        match j {
            0 => d,
            1 => mc(d, C1, S1),
            2 => _mm_mul_pd(_mm_add_pd(d, mul_j(d, inverse)), r),
            3 => mc(d, S1, C1),
            4 => mul_j(d, inverse),
            5 => mc(d, -S1, C1),
            6 => _mm_mul_pd(_mm_sub_pd(mul_j(d, inverse), d), r),
            _ => mc(d, -C1, S1),
        }
    });
    let (even, odd) = (dft8(a, inverse), dft8(b, inverse));
    std::array::from_fn(|i| if i % 2 == 0 { even[i / 2] } else { odd[i / 2] })
}

/// The SSE2 form of `ComplexFft::dit16_stage` (decimation in time): current length `n` (at least
/// 16), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 16-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn dit16_stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    let total = twiddle.len(); // the length of the plan
    assert!(n >= 16 && n.is_power_of_two() && s.is_power_of_two() && n * s == total);
    assert!(src.len() >= total && dst.len() >= total);
    let kv = _mm_set1_pd(k);
    let m = n / 16;
    let step = total / n;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for p in 0..m {
        let tw: [(__m128d, __m128d); 16] = std::array::from_fn(|j| factor(twiddle[j * p * step], inverse));
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `16 * p + 15 < n`, `p + 15 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let u: [__m128d; 16] = std::array::from_fn(|j| mul(load(sp.add(q + s * (16 * p + j))), tw[j].0, tw[j].1));
                for (r, v) in dft16(u, inverse).into_iter().enumerate() {
                    store(dp.add(q + s * (p + r * m)), if SCALE { _mm_mul_pd(v, kv) } else { v });
                }
            }
        }
    }
}


/// One `Complex` in a vector, for the butterflies of `mixed::stage_r` (D65). The operations are
/// those of `Complex`, in the same order and without fused multiply-add, so the results have the
/// same bits.
///
/// SAFETY of the intrinsics in the impls below: they need the CPU feature (SSE2 or NEON), which
/// is part of the baseline of the target; a `Cx2` is made and used only inside `mixed_stage`,
/// which has the target feature, and a plan calls that only if `Isa::is_available` found it.
#[derive(Clone, Copy)]
pub(crate) struct Cx2(__m128d);

impl std::ops::Add for Cx2 {
    type Output = Cx2;
    #[inline(always)]
    fn add(self, o: Cx2) -> Cx2 {
        // SAFETY: see `Cx2`.
        Cx2(unsafe { _mm_add_pd(self.0, o.0) })
    }
}

impl std::ops::Sub for Cx2 {
    type Output = Cx2;
    #[inline(always)]
    fn sub(self, o: Cx2) -> Cx2 {
        // SAFETY: see `Cx2`.
        Cx2(unsafe { _mm_sub_pd(self.0, o.0) })
    }
}

impl std::ops::Mul for Cx2 {
    type Output = Cx2;
    /// `a * w`: `re * w.re - im * w.im` and `im * w.re + re * w.im`, the sign of the first
    /// `w.im` folded into the factor (see the head of the file).
    #[inline(always)]
    fn mul(self, w: Cx2) -> Cx2 {
        // SAFETY: see `Cx2`.
        unsafe {
            let wr = _mm_unpacklo_pd(w.0, w.0);
            let wi = _mm_xor_pd(_mm_unpackhi_pd(w.0, w.0), _mm_set_pd(0.0, -0.0)); // [-w.im, w.im]
            Cx2(mul(self.0, wr, wi))
        }
    }
}

impl crate::mixed::Cx for Cx2 {
    #[inline(always)]
    fn zero() -> Self {
        Cx2(unsafe { _mm_setzero_pd() })
    }
    #[inline(always)]
    fn of(c: Complex) -> Self {
        Self::load(&c)
    }
    #[inline(always)]
    fn load(c: &Complex) -> Self {
        // SAFETY: `c` is a reference to one `Complex`, `repr(C)` of two `f64` (16 bytes).
        Cx2(unsafe { _mm_loadu_pd(c as *const Complex as *const f64) })
    }
    #[inline(always)]
    fn store(self, c: &mut Complex) {
        // SAFETY: `c` is a reference to one `Complex`, `repr(C)` of two `f64` (16 bytes).
        unsafe { _mm_storeu_pd(c as *mut Complex as *mut f64, self.0) }
    }
    #[inline(always)]
    fn scale(self, k: f64) -> Self {
        Cx2(unsafe { _mm_mul_pd(self.0, _mm_set1_pd(k)) })
    }
    #[inline(always)]
    fn mj<const INV: bool>(self) -> Self {
        Cx2(unsafe { mul_j(self.0, INV) })
    }
}

/// The SSE2 form of `mixed::stage` for the radix `R` (D65): `mixed::stage_r` on `Cx2`.
///
/// # Safety
/// The CPU must support SSE2.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn mixed_stage<const R: usize, const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    inverse: bool,
    k: f64,
) {
    if inverse {
        crate::mixed::stage_r::<Cx2, R, SCALE, true>(src, dst, twiddle, n, s, k)
    } else {
        crate::mixed::stage_r::<Cx2, R, SCALE, false>(src, dst, twiddle, n, s, k)
    }
}

/// `z` conjugated: the sign of the imaginary part flipped, as `Complex::conj`.
#[inline]
#[target_feature(enable = "sse2")]
fn conj(z: __m128d) -> __m128d {
    _mm_xor_pd(z, _mm_set_pd(-0.0, 0.0))
}

/// The whole split of `RealFft::process_fwd` for a short transform (`n` even, from 4 to 32, D142): every bin
/// `k = 0 ..= m / 2` (`m = n / 2`) and its mirrors, one `Complex` per vector, with the arithmetic of the
/// scalar `split_fwd_bins` in the same order and the same stores: `a = y[k]`, `b = conj y[m - k]` (`y[0]`
/// for `k = 0`), `c = u[k] (a - b)`, `y[k] = a - c` and `y[m - k] = conj(b + c)`, both times `f` with
/// `SCALED`, then for `k > 0` `y[n - k]` and `y[m + k]` their conjugates.
///
/// # Safety
/// The CPU must support SSE2. `yp` points to the `n` values of `y`, which nothing else reads or writes
/// during the call.
#[target_feature(enable = "sse2")]
pub(crate) unsafe fn real_split_fwd_all<const SCALED: bool>(yp: *mut Complex, n: usize, u: &[Complex], f: f64) {
    let m = n / 2;
    assert!(n >= 4 && n.is_multiple_of(2) && u.len() == m / 2 + 1);
    let fv = _mm_set1_pd(f);
    let scaled = |v| if SCALED { _mm_mul_pd(v, fv) } else { v };
    // Bin 0: `b = conj y[0]`, no mirrors. Indices 0 and `m < n`.
    // SAFETY: in bounds by the assertion; the values are this call's alone (the caller's guarantee).
    unsafe {
        let a = load(yp);
        let b = conj(a);
        let (wr, wi) = factor(u[0], false);
        let c = mul(_mm_sub_pd(a, b), wr, wi);
        store(yp, scaled(_mm_sub_pd(a, c)));
        store(yp.add(m), scaled(conj(_mm_add_pd(b, c))));
    }
    for (k, &w) in u.iter().enumerate().skip(1) {
        // `1 <= k <= m / 2`, so `m - k`, `m + k` and `n - k` are below `n`.
        // SAFETY: as for bin 0.
        unsafe {
            let a = load(yp.add(k));
            let b = conj(load(yp.add(m - k)));
            let (wr, wi) = factor(w, false);
            let c = mul(_mm_sub_pd(a, b), wr, wi);
            let (lo, hi) = (scaled(_mm_sub_pd(a, c)), scaled(conj(_mm_add_pd(b, c))));
            store(yp.add(k), lo);
            store(yp.add(m - k), hi);
            store(yp.add(n - k), conj(lo));
            store(yp.add(m + k), conj(hi));
        }
    }
}
