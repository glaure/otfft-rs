//! NEON stages (README step 6, D34). One `float64x2_t` holds one `Complex`, as in `sse2.rs`, so a
//! stage needs no special case for the stride.
//!
//! NEON is part of the AArch64 baseline; `Isa::Neon` still checks it at run time like the other
//! sets: a function with a target feature is called only by a plan whose `Isa` found that
//! feature.
//!
//! The arithmetic is the same additions and multiplications as the scalar stages, in the same
//! order and without fused multiply-add (`vmulq_f64` then `vaddq_f64`, never `vfmaq_f64`), so the
//! result equals the scalar one bit for bit. As in `sse2.rs` the sign of the second product is
//! folded into the factor: `re * wr + im * (-wi)` is `re * wr - im * wi` exactly.

use crate::Complex;
use std::arch::aarch64::*;

/// `a * w`, with `w` given as `wr = [w.re, w.re]` and `wi = [-w.im, w.im]`.
#[inline]
#[target_feature(enable = "neon")]
fn mul(a: float64x2_t, wr: float64x2_t, wi: float64x2_t) -> float64x2_t {
    let swapped = vextq_f64::<1>(a, a); // [im, re]
    // low: re * wr + im * (-wi), high: im * wr + re * wi
    vaddq_f64(vmulq_f64(a, wr), vmulq_f64(swapped, wi))
}

/// The factor `w` (conjugated for the inverse) as the pair that `mul` takes.
#[inline]
#[target_feature(enable = "neon")]
fn factor(w: Complex, inverse: bool) -> (float64x2_t, float64x2_t) {
    let w = if inverse { w.conj() } else { w };
    (vdupq_n_f64(w.re), vcombine_f64(vdup_n_f64(-w.im), vdup_n_f64(w.im)))
}

/// Multiplication by -i (forward) or +i (inverse): `(re, im)` to `(im, -re)` or `(-im, re)`.
#[inline]
#[target_feature(enable = "neon")]
fn mul_j(z: float64x2_t, inverse: bool) -> float64x2_t {
    const SIGN: u64 = 1 << 63; // the sign bit of an `f64`
    let swapped = vextq_f64::<1>(z, z);
    // flip the sign of the low lane (forward) or of the high lane (inverse)
    let mask = if inverse { vcombine_u64(vdup_n_u64(SIGN), vdup_n_u64(0)) } else { vcombine_u64(vdup_n_u64(0), vdup_n_u64(SIGN)) };
    vreinterpretq_f64_u64(veorq_u64(vreinterpretq_u64_f64(swapped), mask))
}

#[inline]
#[target_feature(enable = "neon")]
fn load(p: *const Complex) -> float64x2_t {
    // SAFETY: the callers pass a pointer to one `Complex` (16 bytes) inside a slice.
    unsafe { vld1q_f64(p as *const f64) }
}

#[inline]
#[target_feature(enable = "neon")]
fn store(p: *mut Complex, v: float64x2_t) {
    // SAFETY: the callers pass a pointer to one `Complex` (16 bytes) inside a slice.
    unsafe { vst1q_f64(p as *mut f64, v) }
}

/// The 4-point DFT of `a, b, c, d` without twiddles, in the order of the scalar `radix4_stage`.
#[inline]
#[target_feature(enable = "neon")]
fn dft4(a: float64x2_t, b: float64x2_t, c: float64x2_t, d: float64x2_t, inverse: bool) -> [float64x2_t; 4] {
    let apc = vaddq_f64(a, c);
    let amc = vsubq_f64(a, c);
    let bpd = vaddq_f64(b, d);
    let jbmd = mul_j(vsubq_f64(b, d), inverse);
    [vaddq_f64(apc, bpd), vaddq_f64(amc, jbmd), vsubq_f64(apc, bpd), vsubq_f64(amc, jbmd)]
}

/// The NEON form of `ComplexFft::radix4_stage`: current length `n` (at least 8), stride `s`, both
/// powers of two. `twiddle` is the table of the plan (`n * s` entries).
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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

/// The NEON form of `ComplexFft::radix4_last`: the radix-4 stage with `n = 4` (all twiddle
/// factors 1), `s` a power of two, with the scale `k` applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
pub(crate) unsafe fn radix4_last<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    s: usize,
    inverse: bool,
    k: f64,
) {
    assert!(s >= 1 && src.len() >= 4 * s && dst.len() >= 4 * s);
    let kv = vdupq_n_f64(k);
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for q in 0..s {
        // SAFETY: `q < s`, so every index is below `4 * s`, the asserted length.
        unsafe {
            let o = dft4(load(sp.add(q)), load(sp.add(q + s)), load(sp.add(q + 2 * s)), load(sp.add(q + 3 * s)), inverse);
            for (j, v) in o.into_iter().enumerate() {
                store(dp.add(q + j * s), if SCALE { vmulq_f64(v, kv) } else { v });
            }
        }
    }
}

/// The NEON form of `ComplexFft::radix8_stage`: current length `n` (at least 8), stride `s`, both
/// powers of two, `twiddle` the table of the plan (`n * s` entries). Same tiles as the scalar
/// stage (the eight input streams are `total / 8` apart, a power of two, so they share cache
/// sets): a tile of `TILE` butterflies is read stream by stream, then written butterfly by
/// butterfly. The scale `k` is applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
    let kv = vdupq_n_f64(k);
    let step = total / n;
    let span = total / 8; // distance of the input streams, and number of butterflies
    let shift = s.trailing_zeros();
    let len = TILE.min(span); // a power of two, so it divides `span`
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let r = vdupq_n_f64(std::f64::consts::FRAC_1_SQRT_2);
    let zero = vdupq_n_f64(0.0);
    let mut a = [[zero; TILE]; 4];
    let mut b = [[zero; TILE]; 4];
    for t0 in (0..span).step_by(len) {
        for j in 0..4 {
            for u in 0..len {
                // Indices are below `8 * span = total`: `t0 + u < span`, `j + 4 < 8`.
                // SAFETY: in bounds by the assertion on the lengths, see above.
                let (x, y) = unsafe { (load(sp.add(j * span + t0 + u)), load(sp.add((j + 4) * span + t0 + u))) };
                let d = vsubq_f64(x, y);
                a[j][u] = vaddq_f64(x, y);
                // times exp(-+2 pi i j / 8): 1, (1 -+ i)/sqrt 2, -+i, (-1 -+ i)/sqrt 2
                b[j][u] = match j {
                    0 => d,
                    1 => vmulq_f64(vaddq_f64(d, mul_j(d, inverse)), r),
                    2 => mul_j(d, inverse),
                    _ => vmulq_f64(vsubq_f64(mul_j(d, inverse), d), r),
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
                unsafe { store(dp.add(out + s * rr), if SCALE { vmulq_f64(v, kv) } else { v }) };
            }
        }
    }
}

/// The 8-point DFT of `u`, in the order of the `dft8` closure of the scalar `radix16_stage`.
#[inline]
#[target_feature(enable = "neon")]
fn dft8(u: [float64x2_t; 8], inverse: bool) -> [float64x2_t; 8] {
    let r = vdupq_n_f64(std::f64::consts::FRAC_1_SQRT_2);
    let a: [float64x2_t; 4] = std::array::from_fn(|j| vaddq_f64(u[j], u[j + 4]));
    let d: [float64x2_t; 4] = std::array::from_fn(|j| vsubq_f64(u[j], u[j + 4]));
    let b1 = vmulq_f64(vaddq_f64(d[1], mul_j(d[1], inverse)), r);
    let b3 = vmulq_f64(vsubq_f64(mul_j(d[3], inverse), d[3]), r);
    let even = dft4(a[0], a[1], a[2], a[3], inverse);
    let odd = dft4(d[0], b1, mul_j(d[2], inverse), b3, inverse);
    [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
}

/// The NEON form of `ComplexFft::radix16_stage`: current length `n` (at least 16), stride `s`,
/// both powers of two, `twiddle` the table of the plan (`n * s` entries). Same tiles as the scalar
/// stage. The scale `k` is applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
    let kv = vdupq_n_f64(k);
    let step = total / n;
    let span = total / 16; // distance of the input streams, and number of butterflies
    let shift = s.trailing_zeros();
    let len = TILE.min(span); // a power of two, so it divides `span`
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    let r = vdupq_n_f64(std::f64::consts::FRAC_1_SQRT_2);
    let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
    // multiplication by `cr + i * sg * ci`
    let mc = |z: float64x2_t, cr: f64, ci: f64| {
        let (wr, wi) = factor(Complex::new(cr, sg * ci), false);
        mul(z, wr, wi)
    };
    let zero = vdupq_n_f64(0.0);
    let mut a = [[zero; TILE]; 8];
    let mut b = [[zero; TILE]; 8];
    for t0 in (0..span).step_by(len) {
        for j in 0..8 {
            for u in 0..len {
                // Indices are below `16 * span = total`: `t0 + u < span`, `j + 8 < 16`.
                // SAFETY: in bounds by the assertion on the lengths, see above.
                let (x, y) = unsafe { (load(sp.add(j * span + t0 + u)), load(sp.add((j + 8) * span + t0 + u))) };
                let d = vsubq_f64(x, y);
                a[j][u] = vaddq_f64(x, y);
                // times exp(-+2 pi i j / 16)
                b[j][u] = match j {
                    0 => d,
                    1 => mc(d, C1, S1),
                    2 => vmulq_f64(vaddq_f64(d, mul_j(d, inverse)), r),
                    3 => mc(d, S1, C1),
                    4 => mul_j(d, inverse),
                    5 => mc(d, -S1, C1),
                    6 => vmulq_f64(vsubq_f64(mul_j(d, inverse), d), r),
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
                    unsafe { store(dp.add(out + s * rr), if SCALE { vmulq_f64(v, kv) } else { v }) };
                }
            }
        }
    }
}

/// The NEON form of `ComplexFft::dit4_stage` (decimation in time): current length `n` (at least
/// 8), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 4-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
    let kv = vdupq_n_f64(k);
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
                    store(dp.add(q + s * (p + j * m)), if SCALE { vmulq_f64(v, kv) } else { v });
                }
            }
        }
    }
}

/// The NEON form of `ComplexFft::dit8_stage` (decimation in time): current length `n` (at least
/// 8), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 8-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
    let kv = vdupq_n_f64(k);
    let m = n / 8;
    let step = total / n;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for p in 0..m {
        let tw: [(float64x2_t, float64x2_t); 8] = std::array::from_fn(|j| factor(twiddle[j * p * step], inverse));
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `8 * p + 7 < n`, `p + 7 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let u: [float64x2_t; 8] = std::array::from_fn(|j| mul(load(sp.add(q + s * (8 * p + j))), tw[j].0, tw[j].1));
                for (r, v) in dft8(u, inverse).into_iter().enumerate() {
                    store(dp.add(q + s * (p + r * m)), if SCALE { vmulq_f64(v, kv) } else { v });
                }
            }
        }
    }
}

/// The 16-point DFT of `u`, in the order of the scalar `dit16_stage`: two 8-point DFTs, of the
/// sums `u[j] + u[j + 8]` and of the differences times `exp(-+2 pi i j / 16)`.
#[inline]
#[target_feature(enable = "neon")]
fn dft16(u: [float64x2_t; 16], inverse: bool) -> [float64x2_t; 16] {
    const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
    const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
    let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
    let r = vdupq_n_f64(std::f64::consts::FRAC_1_SQRT_2);
    // multiplication by `cr + i * sg * ci`
    let mc = |z: float64x2_t, cr: f64, ci: f64| {
        let (wr, wi) = factor(Complex::new(cr, sg * ci), false);
        mul(z, wr, wi)
    };
    let a: [float64x2_t; 8] = std::array::from_fn(|j| vaddq_f64(u[j], u[j + 8]));
    let b: [float64x2_t; 8] = std::array::from_fn(|j| {
        let d = vsubq_f64(u[j], u[j + 8]);
        match j {
            0 => d,
            1 => mc(d, C1, S1),
            2 => vmulq_f64(vaddq_f64(d, mul_j(d, inverse)), r),
            3 => mc(d, S1, C1),
            4 => mul_j(d, inverse),
            5 => mc(d, -S1, C1),
            6 => vmulq_f64(vsubq_f64(mul_j(d, inverse), d), r),
            _ => mc(d, -C1, S1),
        }
    });
    let (even, odd) = (dft8(a, inverse), dft8(b, inverse));
    std::array::from_fn(|i| if i % 2 == 0 { even[i / 2] } else { odd[i / 2] })
}

/// The NEON form of `ComplexFft::dit16_stage` (decimation in time): current length `n` (at least
/// 16), stride `s`, both powers of two, `twiddle` the table of the plan (`n * s` entries). The
/// inputs are multiplied by the twiddle factors, then the 16-point DFT follows. The scale `k` is
/// applied if `SCALE`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
    let kv = vdupq_n_f64(k);
    let m = n / 16;
    let step = total / n;
    let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
    for p in 0..m {
        let tw: [(float64x2_t, float64x2_t); 16] = std::array::from_fn(|j| factor(twiddle[j * p * step], inverse));
        for q in 0..s {
            // Indices are below `s * n = total`: `q < s`, `16 * p + 15 < n`, `p + 15 * m < n`.
            // SAFETY: in bounds by the assertion on the lengths, see above.
            unsafe {
                let u: [float64x2_t; 16] = std::array::from_fn(|j| mul(load(sp.add(q + s * (16 * p + j))), tw[j].0, tw[j].1));
                for (r, v) in dft16(u, inverse).into_iter().enumerate() {
                    store(dp.add(q + s * (p + r * m)), if SCALE { vmulq_f64(v, kv) } else { v });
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
pub(crate) struct Cx2(float64x2_t);

impl std::ops::Add for Cx2 {
    type Output = Cx2;
    #[inline(always)]
    fn add(self, o: Cx2) -> Cx2 {
        // SAFETY: see `Cx2`.
        Cx2(unsafe { vaddq_f64(self.0, o.0) })
    }
}

impl std::ops::Sub for Cx2 {
    type Output = Cx2;
    #[inline(always)]
    fn sub(self, o: Cx2) -> Cx2 {
        // SAFETY: see `Cx2`.
        Cx2(unsafe { vsubq_f64(self.0, o.0) })
    }
}

impl std::ops::Mul for Cx2 {
    type Output = Cx2;
    /// `a * w`: `re * w.re - im * w.im` and `im * w.re + re * w.im`, the sign of the first
    /// `w.im` folded into the factor (see the head of the file).
    #[inline(always)]
    fn mul(self, w: Cx2) -> Cx2 {
        const SIGN: u64 = 1 << 63; // the sign bit of an `f64`
        // SAFETY: see `Cx2`.
        unsafe {
            let wr = vdupq_laneq_f64::<0>(w.0);
            let mask = vcombine_u64(vdup_n_u64(SIGN), vdup_n_u64(0));
            let wi = vreinterpretq_f64_u64(veorq_u64(vreinterpretq_u64_f64(vdupq_laneq_f64::<1>(w.0)), mask)); // [-w.im, w.im]
            Cx2(mul(self.0, wr, wi))
        }
    }
}

impl crate::mixed::Cx for Cx2 {
    #[inline(always)]
    fn zero() -> Self {
        Cx2(unsafe { vdupq_n_f64(0.0) })
    }
    #[inline(always)]
    fn of(c: Complex) -> Self {
        Self::load(&c)
    }
    #[inline(always)]
    fn load(c: &Complex) -> Self {
        // SAFETY: `c` is a reference to one `Complex`, `repr(C)` of two `f64` (16 bytes).
        Cx2(unsafe { vld1q_f64(c as *const Complex as *const f64) })
    }
    #[inline(always)]
    fn store(self, c: &mut Complex) {
        // SAFETY: `c` is a reference to one `Complex`, `repr(C)` of two `f64` (16 bytes).
        unsafe { vst1q_f64(c as *mut Complex as *mut f64, self.0) }
    }
    #[inline(always)]
    fn scale(self, k: f64) -> Self {
        Cx2(unsafe { vmulq_n_f64(self.0, k) })
    }
    #[inline(always)]
    fn mj<const INV: bool>(self) -> Self {
        Cx2(unsafe { mul_j(self.0, INV) })
    }
}

/// The NEON form of `mixed::stage` for the radix `R` (D65): `mixed::stage_r` on `Cx2`.
///
/// # Safety
/// The CPU must support NEON.
#[target_feature(enable = "neon")]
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
