//! AVX2 stages (README step 4, D17). One `__m256d` holds two `Complex` values.
//!
//! The stages are written once and compiled three times (D24, D153): `plain` has the target feature
//! `avx2`, `fused` has `avx2` and `fma` and differs only in the complex multiplication, which is one
//! fused multiply-add and subtract there (`Isa::Avx2Fma`), and `evex` has `avx2` and the AVX-512
//! subsets F, DQ and VL with the multiplication of `plain` (`Isa::Avx512`).
//!
//! Every function here is `unsafe` for one reason: it has target features, so the caller must
//! have checked `is_x86_feature_detected!` for them. `ComplexFft` does that once, in
//! `Isa::is_available`, and only a plan with the matching `Isa` calls into a module. The memory
//! accesses are inside the slices: each function asserts the length of its buffers on entry, and
//! the index arithmetic below stays under that length (comment at each access).
//!
//! `plain`: the arithmetic is the same additions and multiplications as the scalar stages, in the
//! same order and without fused multiply-add, so the result equals the scalar one bit for bit.
//! `fused`: the same, except that `a * w` and the final subtraction or addition of the complex
//! multiplication are rounded once, so the result differs from the scalar one in the last bits.

use crate::Complex;
use std::arch::x86_64::*;

/// Repeats the block `$b` with `$i` set to 0, 1, ... `$n - 1` (a literal), as separate code:
/// the loops of the register transforms are unrolled by construction, not by the optimiser.
macro_rules! unroll {
    (1, $i:ident, $b:block) => {{ { let $i = 0_usize; $b } }};
    (3, $i:ident, $b:block) => {{ { let $i = 0_usize; $b } { let $i = 1_usize; $b } { let $i = 2_usize; $b } }};
    (2, $i:ident, $b:block) => {{ { let $i = 0_usize; $b } { let $i = 1_usize; $b } }};
    (4, $i:ident, $b:block) => {{ { let $i = 0_usize; $b } { let $i = 1_usize; $b } { let $i = 2_usize; $b } { let $i = 3_usize; $b } }};
    (8, $i:ident, $b:block) => {{ { let $i = 0_usize; $b } { let $i = 1_usize; $b } { let $i = 2_usize; $b } { let $i = 3_usize; $b } { let $i = 4_usize; $b } { let $i = 5_usize; $b } { let $i = 6_usize; $b } { let $i = 7_usize; $b } }};
}

/// `unroll!` for the half `h` of an odd radix (1, 2 or 3).
macro_rules! unroll_h {
    ($n:expr, $i:ident, $b:block) => {
        match $n {
            1 => unroll!(1, $i, $b),
            2 => unroll!(2, $i, $b),
            3 => unroll!(3, $i, $b),
            _ => unreachable!("1, 2 or 3"),
        }
    };
}

/// `unroll!` for a count that is a constant of the function (2, 4 or 8).
macro_rules! unroll_n {
    ($n:expr, $i:ident, $b:block) => {
        match $n {
            2 => unroll!(2, $i, $b),
            4 => unroll!(4, $i, $b),
            8 => unroll!(8, $i, $b),
            _ => unreachable!("2, 4 or 8"),
        }
    };
}

/// `a * wr` and `swapped * wi` combined without fused multiply-add: two products, then the
/// alternating subtraction and addition.
macro_rules! cmul_plain {
    ($a:expr, $wr:expr, $swapped:expr, $wi:expr) => {
        _mm256_addsub_pd(_mm256_mul_pd($a, $wr), _mm256_mul_pd($swapped, $wi))
    };
}

/// The same with the first product fused into the alternating subtraction and addition.
macro_rules! cmul_fused {
    ($a:expr, $wr:expr, $swapped:expr, $wi:expr) => {
        _mm256_fmaddsub_pd($a, $wr, _mm256_mul_pd($swapped, $wi))
    };
}

/// A length that is a constant of the caller (`Fixed`) or known only at run time (`usize`), so that one
/// loop is compiled both for a plan of any length and with its lengths as constants (D138).
pub(crate) trait Len: Copy {
    fn get(self) -> usize;
}

impl Len for usize {
    #[inline(always)]
    fn get(self) -> usize {
        self
    }
}

/// The length `N` as a constant (`Len`).
#[derive(Clone, Copy)]
pub(crate) struct Fixed<const N: usize>;

impl<const N: usize> Len for Fixed<N> {
    #[inline(always)]
    fn get(self) -> usize {
        N
    }
}

/// Defines the module `$name` with all the stages, compiled with the target features
/// `$features` and the complex multiplication `$cmul`.
macro_rules! stages {
    ($name:ident, $features:literal, $cmul:ident) => {
        pub(crate) mod $name {
            use super::*;

        /// `a * w` for two complex values in `a` and the factor `w` (real and imaginary part broadcast
        /// in `wr` and `wi`).
        #[inline]
        #[target_feature(enable = $features)]
        fn mul(a: __m256d, wr: __m256d, wi: __m256d) -> __m256d {
            let swapped = _mm256_permute_pd::<0b0101>(a); // [im, re] of each value
            // even lanes: re * wr - im * wi, odd lanes: im * wr + re * wi
            $cmul!(a, wr, swapped, wi)
        }

        /// Multiplication by -i (forward) or +i (inverse): `(re, im)` to `(im, -re)` or `(-im, re)`.
        #[inline]
        #[target_feature(enable = $features)]
        fn mul_j(z: __m256d, inverse: bool) -> __m256d {
            let swapped = _mm256_permute_pd::<0b0101>(z);
            let sign = if inverse { _mm256_set_pd(0.0, -0.0, 0.0, -0.0) } else { _mm256_set_pd(-0.0, 0.0, -0.0, 0.0) };
            _mm256_xor_pd(swapped, sign)
        }

        #[inline]
        #[target_feature(enable = $features)]
        fn load(p: *const Complex) -> __m256d {
            // SAFETY: the callers pass a pointer to two `Complex` (32 bytes) inside a slice.
            unsafe { _mm256_loadu_pd(p as *const f64) }
        }

        #[inline]
        #[target_feature(enable = $features)]
        fn store(p: *mut Complex, v: __m256d) {
            // SAFETY: the callers pass a pointer to two `Complex` (32 bytes) inside a slice.
            unsafe { _mm256_storeu_pd(p as *mut f64, v) }
        }

        /// The 4-point DFT of `a, b, c, d` without twiddles, in the order of the scalar `radix4_stage`.
        #[inline]
        #[target_feature(enable = $features)]
        fn dft4(a: __m256d, b: __m256d, c: __m256d, d: __m256d, inverse: bool) -> [__m256d; 4] {
            let apc = _mm256_add_pd(a, c);
            let amc = _mm256_sub_pd(a, c);
            let bpd = _mm256_add_pd(b, d);
            let jbmd = mul_j(_mm256_sub_pd(b, d), inverse);
            [
                _mm256_add_pd(apc, bpd),
                _mm256_add_pd(amc, jbmd),
                _mm256_sub_pd(apc, bpd),
                _mm256_sub_pd(amc, jbmd),
            ]
        }

        /// The AVX2 form of `ComplexFft::radix4_stage`: current length `n` (at least 8), stride `s`, with
        /// `s` a power of two and at least 2. `twiddle` is the table of the plan (`total` entries).
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix4_stage(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
        ) {
            let total = n * s; // the length of the plan
            assert!(s >= 2 && s.is_multiple_of(2) && n >= 8 && twiddle.len() == total);
            assert!(src.len() >= total && dst.len() >= total);
            let m = n / 4;
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let plan_step = total / n; // twiddle index of `exp(-2 pi i / n)`
            for p in 0..m {
                let tw = |k: usize| {
                    let w = twiddle[k * p * plan_step];
                    if inverse { w.conj() } else { w }
                };
                let (w1, w2, w3) = (tw(1), tw(2), tw(3));
                let (w1r, w1i) = (_mm256_set1_pd(w1.re), _mm256_set1_pd(w1.im));
                let (w2r, w2i) = (_mm256_set1_pd(w2.re), _mm256_set1_pd(w2.im));
                let (w3r, w3i) = (_mm256_set1_pd(w3.re), _mm256_set1_pd(w3.im));
                if s.is_multiple_of(4) {
                    // four butterflies `q` to `q + 3` per step, each output stream's two vectors stored one
                    // after the other, as the C++ OTFFT's stage and `radix8_mid` (D137, D143)
                    for q in (0..s).step_by(4) {
                        // Indices are below `s * n = total`: `q + 3 < s`, `p + 3 * m < n`.
                        // SAFETY: in bounds by the assertion on the lengths, see above.
                        unsafe {
                            let at = |j: usize, h: usize| load(sp.add(q + h + s * (p + j * m)));
                            let [a0, a1, a2, a3] = dft4(at(0, 0), at(1, 0), at(2, 0), at(3, 0), inverse);
                            let [b0, b1, b2, b3] = dft4(at(0, 2), at(1, 2), at(2, 2), at(3, 2), inverse);
                            let o = q + s * (4 * p);
                            store(dp.add(o), a0);
                            store(dp.add(o + 2), b0);
                            store(dp.add(o + s), mul(a1, w1r, w1i));
                            store(dp.add(o + s + 2), mul(b1, w1r, w1i));
                            store(dp.add(o + 2 * s), mul(a2, w2r, w2i));
                            store(dp.add(o + 2 * s + 2), mul(b2, w2r, w2i));
                            store(dp.add(o + 3 * s), mul(a3, w3r, w3i));
                            store(dp.add(o + 3 * s + 2), mul(b3, w3r, w3i));
                        }
                    }
                    continue;
                }
                for q in (0..s).step_by(2) {
                    // Indices are below `s * n = total`: `q + 1 < s`, `p + 3 * m < n`.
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

        /// The AVX2 form of `ComplexFft::radix4_stage` for the first stage (`s = 1`), `n` a power of two
        /// and at least 8: the butterflies `p` and `p + 1` (`p` even) in one vector, as in
        /// `radix8_stage`. `twiddle` is the table of the plan (`n` entries, so the step is 1).
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix4_first(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            inverse: bool,
        ) {
            let n = twiddle.len();
            assert!(n >= 8 && n.is_power_of_two() && src.len() >= n && dst.len() >= n);
            let m = n / 4; // even
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            for p in (0..m).step_by(2) {
                let tw = |k: usize| twiddle_pair(twiddle[k * p], twiddle[k * (p + 1)], inverse);
                let ((w1r, w1i), (w2r, w2i), (w3r, w3i)) = (tw(1), tw(2), tw(3));
                // SAFETY: `p + 1 < m`, so the loads are below `4 * m = n` and the stores below
                // `4 * (p + 2) <= n`, the asserted lengths.
                unsafe {
                    let [o0, o1, o2, o3] = dft4(
                        load(sp.add(p)),
                        load(sp.add(p + m)),
                        load(sp.add(p + 2 * m)),
                        load(sp.add(p + 3 * m)),
                        inverse,
                    );
                    let (o1, o2, o3) = (mul(o1, w1r, w1i), mul(o2, w2r, w2i), mul(o3, w3r, w3i));
                    // low lanes: the outputs of `p`; high lanes: of `p + 1`
                    store(dp.add(4 * p), _mm256_permute2f128_pd::<0x20>(o0, o1));
                    store(dp.add(4 * p + 2), _mm256_permute2f128_pd::<0x20>(o2, o3));
                    store(dp.add(4 * p + 4), _mm256_permute2f128_pd::<0x31>(o0, o1));
                    store(dp.add(4 * p + 6), _mm256_permute2f128_pd::<0x31>(o2, o3));
                }
            }
        }

        /// The AVX2 form of `ComplexFft::dit4_stage` (decimation in time): current length `n` (at
        /// least 8), stride `s`, both powers of two. The inputs are multiplied by the twiddle
        /// factors, then the 4-point DFT follows. With `s >= 2` two neighbouring `q` share `p` and
        /// the twiddle factors. With `s = 1` (the last stage, `n` the length of the plan) one vector
        /// holds the butterflies `p` and `p + 1`: their inputs `4p + j` and `4p + 4 + j` are
        /// sorted into one vector per `j`, each lane with its own twiddle factor, and the outputs
        /// `p + j m` and `p + 1 + j m` are neighbours.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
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
            let kv = _mm256_set1_pd(k);
            let m = n / 4; // even when `s = 1`, since `n >= 8`
            let step = total / n;
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            if s == 1 {
                for p in (0..m).step_by(2) {
                    // SAFETY: `p + 1 < m`, so the loads (`4 * p + 7 < 4 * m = total`) and the
                    // stores (`p + 1 + 3 * m < 4 * m`) are inside the asserted lengths.
                    let (x0, x1, x2, x3) = unsafe {
                        (load(sp.add(4 * p)), load(sp.add(4 * p + 2)), load(sp.add(4 * p + 4)), load(sp.add(4 * p + 6)))
                    };
                    // x0 = [4p, 4p+1], x1 = [4p+2, 4p+3], x2 = [4p+4, 4p+5], x3 = [4p+6, 4p+7]
                    let a = _mm256_permute2f128_pd::<0x20>(x0, x2); // [4p, 4p+4]
                    let b = _mm256_permute2f128_pd::<0x31>(x0, x2); // [4p+1, 4p+5]
                    let c = _mm256_permute2f128_pd::<0x20>(x1, x3); // [4p+2, 4p+6]
                    let d = _mm256_permute2f128_pd::<0x31>(x1, x3); // [4p+3, 4p+7]
                    let tw = |j: usize| twiddle_pair(twiddle[j * p * step], twiddle[j * (p + 1) * step], inverse);
                    let ((w1r, w1i), (w2r, w2i), (w3r, w3i)) = (tw(1), tw(2), tw(3));
                    let o = dft4(a, mul(b, w1r, w1i), mul(c, w2r, w2i), mul(d, w3r, w3i), inverse);
                    for (j, v) in o.into_iter().enumerate() {
                        // SAFETY: see above.
                        unsafe { store(dp.add(p + j * m), scale_if::<SCALE>(v, kv)) };
                    }
                }
                return;
            }
            for p in 0..m {
                let tw = |j: usize| {
                    let w = twiddle[j * p * step];
                    let w = if inverse { w.conj() } else { w };
                    (_mm256_set1_pd(w.re), _mm256_set1_pd(w.im))
                };
                let ((w1r, w1i), (w2r, w2i), (w3r, w3i)) = (tw(1), tw(2), tw(3));
                for q in (0..s).step_by(2) {
                    // Indices are below `s * n = total`: `q + 1 < s`, `4 * p + 3 < n`.
                    // SAFETY: in bounds by the assertion on the lengths, see above.
                    unsafe {
                        let a = load(sp.add(q + s * (4 * p)));
                        let b = mul(load(sp.add(q + s * (4 * p + 1))), w1r, w1i);
                        let c = mul(load(sp.add(q + s * (4 * p + 2))), w2r, w2i);
                        let d = mul(load(sp.add(q + s * (4 * p + 3))), w3r, w3i);
                        let o = dft4(a, b, c, d, inverse);
                        for (j, v) in o.into_iter().enumerate() {
                            store(dp.add(q + s * (p + j * m)), scale_if::<SCALE>(v, kv));
                        }
                    }
                }
            }
        }

        /// The AVX2 form of `ComplexFft::radix4_last`: `s` a power of two and at least 2.
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix4_last<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            assert!(s >= 2 && s.is_multiple_of(2) && src.len() >= 4 * s && dst.len() >= 4 * s);
            // SAFETY: both slices hold `4 * s` values (asserted) and are distinct (one is `&mut`).
            unsafe { radix4_last_raw::<SCALE>(src.as_ptr(), dst.as_mut_ptr(), s, inverse, k) }
        }

        /// `radix4_last` in place in `x` (D136): each group of four reads all its inputs before it writes
        /// its outputs to the same four places.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix4_last_in_place<const SCALE: bool>(x: &mut [Complex], s: usize, inverse: bool, k: f64) {
            assert!(s >= 2 && s.is_multiple_of(2) && x.len() >= 4 * s);
            let p = x.as_mut_ptr();
            // SAFETY: `x` holds `4 * s` values (asserted); `p` is the one pointer to it used for both.
            unsafe { radix4_last_raw::<SCALE>(p, p, s, inverse, k) }
        }

        /// The loop of `radix4_last`.
        ///
        /// # Safety
        /// The CPU must support the target features; `s` is even and at least 2; `sp` is valid for reads
        /// and `dp` for writes of `4 * s` values; the two are equal or the ranges do not overlap (each
        /// group of four loads all its inputs before it stores to the same indices).
        #[target_feature(enable = $features)]
        unsafe fn radix4_last_raw<const SCALE: bool>(sp: *const Complex, dp: *mut Complex, s: usize, inverse: bool, k: f64) {
            let kv = _mm256_set1_pd(k);
            for q in (0..s).step_by(2) {
                // SAFETY: `q + 1 < s`, so every index is below `4 * s`, the length the caller guarantees.
                unsafe {
                    let o = dft4(
                        load(sp.add(q)),
                        load(sp.add(q + s)),
                        load(sp.add(q + 2 * s)),
                        load(sp.add(q + 3 * s)),
                        inverse,
                    );
                    for (j, v) in o.into_iter().enumerate() {
                        store(dp.add(q + j * s), scale_if::<SCALE>(v, kv));
                    }
                }
            }
        }

        /// `ComplexFft::radix2`, the radix-2 last stage, in pairs `q`, `q + 1` (D140): `dst[q] = src[q] +
        /// src[q + s]` and `dst[q + s] = src[q] - src[q + s]`, times `k` with `SCALE`, the arithmetic of the
        /// scalar stage.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix2_last<const SCALE: bool>(src: &[Complex], dst: &mut [Complex], s: usize, k: f64) {
            assert!(s >= 2 && s.is_multiple_of(2) && src.len() >= 2 * s && dst.len() >= 2 * s);
            // SAFETY: both slices hold `2 * s` values (asserted) and are distinct (one is `&mut`).
            unsafe { radix2_last_raw::<SCALE>(src.as_ptr(), dst.as_mut_ptr(), s, k) }
        }

        /// `radix2_last` in place in `x` (D136, D140): each pair reads its two inputs before it writes the
        /// same two places.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix2_last_in_place<const SCALE: bool>(x: &mut [Complex], s: usize, k: f64) {
            assert!(s >= 2 && s.is_multiple_of(2) && x.len() >= 2 * s);
            let p = x.as_mut_ptr();
            // SAFETY: `x` holds `2 * s` values (asserted); `p` is the one pointer to it used for both.
            unsafe { radix2_last_raw::<SCALE>(p, p, s, k) }
        }

        /// The loop of `radix2_last`.
        ///
        /// # Safety
        /// The CPU must support the target features; `s` is even and at least 2; `sp` is valid for reads
        /// and `dp` for writes of `2 * s` values; the two are equal or the ranges do not overlap (each pair
        /// loads its inputs before it stores to the same indices).
        #[target_feature(enable = $features)]
        unsafe fn radix2_last_raw<const SCALE: bool>(sp: *const Complex, dp: *mut Complex, s: usize, k: f64) {
            let kv = _mm256_set1_pd(k);
            for q in (0..s).step_by(2) {
                // SAFETY: `q + 1 < s`, so every index is below `2 * s`, the length the caller guarantees.
                unsafe {
                    let (a, b) = (load(sp.add(q)), load(sp.add(q + s)));
                    store(dp.add(q), scale_if::<SCALE>(_mm256_add_pd(a, b), kv));
                    store(dp.add(q + s), scale_if::<SCALE>(_mm256_sub_pd(a, b), kv));
                }
            }
        }

        /// The middle stages of `radix8_stage`, with stride `s` at least 4 (D123), in the loop order of the
        /// C++ OTFFT's stage: for each `p` its eight twiddle factors once, then the butterflies `q` to `q + 3`
        /// per step in a plain loop, each output stream's two vectors stored one after the other (D137), with
        /// no tiles and no arrays of vectors. Same arithmetic as the stage.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix8_mid<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            let kv = _mm256_set1_pd(k);
            let total = twiddle.len(); // the length of the plan
            assert!(s >= 4 && s.is_power_of_two() && n >= 8 && n * s == total);
            assert!(src.len() >= total && dst.len() >= total);
            let (step, span, m) = (total / n, total / 8, n / 8);
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let neg = _mm256_set1_pd(if inverse { -0.0 } else { 0.0 }); // the sign of the imaginary parts
            for p in 0..m {
                // `rr * p * step < 8 * m * step = total`
                // the factors read without bounds checks and conjugated for the inverse by a sign, with no
                // branch (D146)
                let tp = twiddle.as_ptr();
                let w: [(__m256d, __m256d); 8] = std::array::from_fn(|rr| {
                    // SAFETY: `rr * p * step < 8 * m * step = total`, the asserted length of `twiddle`.
                    let w = unsafe { &*tp.add(rr * p * step) };
                    (_mm256_set1_pd(w.re), _mm256_xor_pd(_mm256_set1_pd(w.im), neg))
                });
                // four butterflies `q` to `q + 3` per step, as the C++ OTFFT's stage: each output stream gets
                // its two vectors (a whole cache line) one after the other (D137)
                for q in (0..s).step_by(4) {
                    let t = p * s + q; // the butterfly, `t + 3 < m * s = span` (`s` is a multiple of 4)
                    // SAFETY: `j * span + t + 3 < 8 * span = total`, the asserted length of `src`.
                    let a = dft8(std::array::from_fn(|j| unsafe { load(sp.add(j * span + t)) }), inverse);
                    let b = dft8(std::array::from_fn(|j| unsafe { load(sp.add(j * span + t + 2)) }), inverse);
                    let out = q + s * 8 * p;
                    for rr in 0..8 {
                        let (wr, wi) = w[rr];
                        // SAFETY: `out + s * rr + 3 < s * 8 * (p + 1) <= s * n = total`.
                        unsafe {
                            store(dp.add(out + s * rr), scale_if::<SCALE>(mul(a[rr], wr, wi), kv));
                            store(dp.add(out + s * rr + 2), scale_if::<SCALE>(mul(b[rr], wr, wi), kv));
                        }
                    }
                }
            }
        }

        /// The loop of `radix8_first` with its table (D119, D135), for `radix8_first` and `dif8_64` (D138).
        ///
        /// # Safety
        /// The CPU must support the target features; `span` is even and at least 2; `sp` is valid for reads
        /// and `dp` for writes of `8 * span` values, in ranges that do not overlap; `tp` is valid for reads
        /// of `7 * row` values, `row >= span`.
        #[inline]
        #[target_feature(enable = $features)]
        unsafe fn radix8_first_table_raw(sp: *const Complex, dp: *mut Complex, tp: *const Complex, span: usize, row: usize, inverse: bool) {
            let neg = _mm256_set1_pd(if inverse { -0.0 } else { 0.0 });
            for t in (0..span).step_by(2) {
                // SAFETY: `t + 1 < span`, so the loads `j * span + t + 1` are below `8 * span`, the length the
                // caller guarantees.
                let o = dft8(std::array::from_fn(|j| unsafe { load(sp.add(j * span + t)) }), inverse);
                let tw = |rr: usize, v: __m256d| {
                    // SAFETY: `(rr - 1) * row + t + 1 < 6 * row + span <= 7 * row`, the guaranteed length of the table.
                    let w = unsafe { load(tp.add((rr - 1) * row + t)) }; // [re(t), im(t), re(t+1), im(t+1)]
                    // as `twiddle_pair`: the real parts and the imaginary parts doubled, the inverse conjugated
                    let (wr, wi) = (_mm256_permute_pd::<0b0000>(w), _mm256_xor_pd(_mm256_permute_pd::<0b1111>(w), neg));
                    mul(v, wr, wi)
                };
                let o: [__m256d; 8] = std::array::from_fn(|rr| if rr == 0 { o[0] } else { tw(rr, o[rr]) });
                for i in 0..4 {
                    // SAFETY: `8 * (t + 1) + 2 * i + 1 < 8 * span`.
                    unsafe {
                        store(dp.add(8 * t + 2 * i), _mm256_permute2f128_pd::<0x20>(o[2 * i], o[2 * i + 1]));
                        store(dp.add(8 * (t + 1) + 2 * i), _mm256_permute2f128_pd::<0x31>(o[2 * i], o[2 * i + 1]));
                    }
                }
            }
        }

        /// The `Dif8` transform of 64 values in place in `x` in one function (D138): the first radix-8 stage
        /// with its table (`table`, the plan's `first`: rows of 8 values and a pad of 8) into a work array on
        /// the stack, then the last stage back into `x`, every length a constant. The arithmetic of the two
        /// stages, so the result keeps the bits of the `Dif8` plan.
        ///
        /// The input comes from `src` if given (D139: the real FFT's half plan reads its input with no copy
        /// first), else from `x`.
        ///
        /// # Safety
        /// The CPU must support the target features; `src`, if given, is valid for reads of 64 values and does
        /// not overlap `x`.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn dif8_64<const SCALE: bool>(src: Option<*const Complex>, x: &mut [Complex], table: &[Complex], inverse: bool, k: f64) {
            const SPAN: usize = 8; // 64 / 8
            const ROW: usize = 16; // `SPAN` and the pad of D135
            assert!(x.len() == 8 * SPAN && table.len() == 7 * ROW);
            // not zeroed (a memset was 16% of the instructions): the first stage writes all 64 values before the
            // last stage reads any
            let mut y = std::mem::MaybeUninit::<[Complex; 8 * SPAN]>::uninit();
            let (xp, yp) = (x.as_mut_ptr(), y.as_mut_ptr() as *mut Complex);
            let src = src.unwrap_or(xp);
            // SAFETY: `x` and `y` hold 64 values each and are distinct; `src` is `x` or holds 64 values apart
            // from `x` (the caller), and is not `y`; `table` holds `7 * ROW` values (asserted); `radix8_first_table_raw` writes every value
            // of `y` (`8 * t + 2 i` and `8 (t + 1) + 2 i` and the next, for every even `t < SPAN` and `i < 4`)
            // before `radix8_last_raw` reads it, and the first stage writes only `y`, so `src` may be `x`.
            unsafe {
                radix8_first_table_raw(src, yp, table.as_ptr(), SPAN, ROW, inverse);
                radix8_last_raw::<SCALE>(yp, xp, SPAN, inverse, k);
            }
        }

        /// The first stage of `radix8_stage` (`s = 1`, `n` the length of the plan, at least 16): the
        /// butterflies `t` and `t + 1` (`t` even) in one vector, each lane with its own twiddle factors,
        /// as a plain loop over the pairs (no tiles, no arrays of vectors). Same arithmetic as the stage.
        /// `table` is the plan's `first` (D119) or empty: with it the factors of a pair come in one load
        /// per `r`, without it from `twiddle` by two scalar loads.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix8_first(src: &[Complex], dst: &mut [Complex], twiddle: &[Complex], table: &[Complex], inverse: bool) {
            let n = twiddle.len();
            assert!(n >= 16 && n.is_power_of_two() && src.len() >= n && dst.len() >= n);
            let span = n / 8; // even
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            // the rows of `table` are `row` values apart, `span` and a pad (D135)
            let row = table.len() / 7;
            if !table.is_empty() && table.len() == 7 * row && row >= span {
                // SAFETY: `src` and `dst` hold `n = 8 * span` values (asserted) and are distinct; `table` holds
                // `7 * row` values with `row >= span` (checked).
                unsafe { radix8_first_table_raw(sp, dp, table.as_ptr(), span, row, inverse) };
                return;
            }
            for t in (0..span).step_by(2) {
                // SAFETY: `t + 1 < span`, so the loads `j * span + t + 1` are below `8 * span = n`.
                let o = dft8(std::array::from_fn(|j| unsafe { load(sp.add(j * span + t)) }), inverse);
                let tw = |rr: usize, v: __m256d| {
                    let (wr, wi) = twiddle_pair(twiddle[rr * t], twiddle[rr * (t + 1)], inverse);
                    mul(v, wr, wi)
                };
                let o: [__m256d; 8] = std::array::from_fn(|rr| if rr == 0 { o[0] } else { tw(rr, o[rr]) });
                for i in 0..4 {
                    // SAFETY: `8 * (t + 1) + 2 * i + 1 < 8 * span = n`.
                    unsafe {
                        // low lanes: outputs `2i` and `2i + 1` of `t`; high lanes: of `t + 1`
                        store(dp.add(8 * t + 2 * i), _mm256_permute2f128_pd::<0x20>(o[2 * i], o[2 * i + 1]));
                        store(dp.add(8 * (t + 1) + 2 * i), _mm256_permute2f128_pd::<0x31>(o[2 * i], o[2 * i + 1]));
                    }
                }
            }
        }

        /// The first stage of `radix16_stage` (`s = 1`, `n` the length of the plan, at least 32), as
        /// `radix8_first`: the butterflies `t` and `t + 1` (`t` even) in one vector, a plain loop over the
        /// pairs, the arithmetic of the stage. `table` is the plan's `first` (D120) or empty: with it the
        /// factors of a pair come in one load per `r`, without it from `twiddle` by two scalar loads.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix16_first(src: &[Complex], dst: &mut [Complex], twiddle: &[Complex], table: &[Complex], inverse: bool) {
            let n = twiddle.len();
            assert!(n >= 32 && n.is_power_of_two() && src.len() >= n && dst.len() >= n);
            let span = n / 16; // even
            // the rows of `table` are `row` values apart, `span` and a pad (D135)
            let row = table.len() / 15;
            let with_table = !table.is_empty() && table.len() == 15 * row && row >= span;
            // SAFETY: `src` and `dst` hold `n = 16 * span` values (asserted) and are distinct; with the table,
            // it holds `15 * row` values, `row >= span` (checked); `twiddle` holds `n` values.
            unsafe { radix16_first_raw(src.as_ptr(), dst.as_mut_ptr(), span, twiddle, with_table.then_some((table.as_ptr(), row)), inverse) }
        }

        /// The loop of `radix16_first`, for it and `dif16_128` (D138): with `table` the factors from the plan's
        /// `first` (its pointer and row length), without it from `twiddle`.
        ///
        /// # Safety
        /// The CPU must support the target features; `span` is even and at least 2; `sp` is valid for reads
        /// and `dp` for writes of `16 * span` values, in ranges that do not overlap; with `table`, its pointer
        /// is valid for reads of `15 * row` values, `row >= span`; without it, `twiddle` holds `16 * span` values.
        #[inline]
        #[target_feature(enable = $features)]
        unsafe fn radix16_first_raw<L: Len>(
            sp: *const Complex,
            dp: *mut Complex,
            span: L,
            twiddle: &[Complex],
            table: Option<(*const Complex, usize)>,
            inverse: bool,
        ) {
            const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
            const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
            let span = span.get();
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
            let mc = |z: __m256d, cr: f64, ci: f64| mul(z, _mm256_set1_pd(cr), _mm256_set1_pd(sg * ci));
            let neg = _mm256_set1_pd(if inverse { -0.0 } else { 0.0 });
            for t in (0..span).step_by(2) {
                // the even outputs, then the odd ones, so that only eight vectors are alive at a time
                // SAFETY: `t + 1 < span`, so the loads `j * span + t + 1` are below `16 * span`, the guaranteed length.
                let x = |j: usize| unsafe { load(sp.add(j * span + t)) };
                let tw = |rr: usize, v: __m256d| {
                    let (wr, wi) = if let Some((tp, row)) = table {
                        // SAFETY: `(rr - 1) * row + t + 1 < 14 * row + span <= 15 * row`, the guaranteed length of the table.
                        let w = unsafe { load(tp.add((rr - 1) * row + t)) };
                        (_mm256_permute_pd::<0b0000>(w), _mm256_xor_pd(_mm256_permute_pd::<0b1111>(w), neg))
                    } else {
                        twiddle_pair(twiddle[rr * t], twiddle[rr * (t + 1)], inverse)
                    };
                    mul(v, wr, wi)
                };
                // output `rr` of `t` (low lane) and of `t + 1` (high lane)
                let put = |rr: usize, v: __m256d| {
                    // SAFETY: `16 * (t + 1) + rr < 16 * span`, the guaranteed length.
                    unsafe { store_halves(dp.add(16 * t + rr), dp.add(16 * (t + 1) + rr), v) }
                };
                let even = dft8(std::array::from_fn(|j| _mm256_add_pd(x(j), x(j + 8))), inverse);
                for (i, v) in even.into_iter().enumerate() {
                    put(2 * i, if i == 0 { v } else { tw(2 * i, v) });
                }
                // the odd half reads the input again (from the cache) through a pointer the optimiser cannot
                // follow, rather than keeping the loads of the even half alive across it, which spilled them
                let sp2 = std::hint::black_box(sp);
                let x = |j: usize| unsafe { load(sp2.add(j * span + t)) };
                let odd = dft8(
                    std::array::from_fn(|j| {
                        let d = _mm256_sub_pd(x(j), x(j + 8));
                        // times exp(-+2 pi i j / 16), as in `radix16_stage`
                        match j {
                            0 => d,
                            1 => mc(d, C1, S1),
                            2 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                            3 => mc(d, S1, C1),
                            4 => mul_j(d, inverse),
                            5 => mc(d, -S1, C1),
                            6 => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                            _ => mc(d, -C1, S1),
                        }
                    }),
                    inverse,
                );
                for (i, v) in odd.into_iter().enumerate() {
                    put(2 * i + 1, tw(2 * i + 1, v));
                }
            }
        }

        /// The `Dif16` transform of 128 values in place in `x` in one function (D138): the first radix-16 stage
        /// with its table (`table`, the plan's `first`: rows of 8 values and a pad of 8) into a work array on
        /// the stack, then the last radix-8 stage back into `x`, every length a constant. The arithmetic of the
        /// two stages, so the result keeps the bits of the `Dif16` plan.
        ///
        /// The input comes from `src` if given, else from `x`, as in `dif8_64`.
        ///
        /// # Safety
        /// The CPU must support the target features; `src`, if given, is valid for reads of 128 values and
        /// does not overlap `x`.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn dif16_128<const SCALE: bool>(src: Option<*const Complex>, x: &mut [Complex], table: &[Complex], inverse: bool, k: f64) {
            const SPAN: usize = 8; // 128 / 16
            const ROW: usize = 16; // `SPAN` and the pad of D135
            assert!(x.len() == 16 * SPAN && table.len() == 15 * ROW);
            // not zeroed: the first stage writes all 128 values before the last stage reads any
            let mut y = std::mem::MaybeUninit::<[Complex; 16 * SPAN]>::uninit();
            let (xp, yp) = (x.as_mut_ptr(), y.as_mut_ptr() as *mut Complex);
            let src = src.unwrap_or(xp);
            // SAFETY: `x` and `y` hold 128 values each and are distinct; `src` is `x` or holds 128 values apart
            // from `x` (the caller), and is not `y`; `table` holds `15 * ROW` values (asserted);
            // `radix16_first_raw` writes every value of `y` (`16 t + rr` and `16 (t + 1) + rr` for every even
            // `t < SPAN` and `rr < 16`) before `radix8_last_raw` reads it, and the first stage writes only `y`,
            // so `src` may be `x`.
            unsafe {
                radix16_first_raw(src, yp, Fixed::<SPAN>, &[], Some((table.as_ptr(), ROW)), inverse);
                radix8_last_raw::<SCALE>(yp, xp, 2 * SPAN, inverse, k);
            }
        }

        /// Stores the low 128 bits of `v` at `lo` and the high 128 bits at `hi`: one `Complex` each.
        ///
        /// # Safety
        /// `lo` and `hi` must each point to a writable `Complex` (16 bytes).
        #[inline]
        #[target_feature(enable = $features)]
        unsafe fn store_halves(lo: *mut Complex, hi: *mut Complex, v: __m256d) {
            // SAFETY: by the caller, 16 bytes are writable at each pointer.
            unsafe {
                _mm_storeu_pd(lo as *mut f64, _mm256_castpd256_pd128(v));
                _mm_storeu_pd(hi as *mut f64, _mm256_extractf128_pd::<1>(v));
            }
        }

        /// The last stage of `radix8_stage`, where `n = 8` and every twiddle factor is 1: the 8-point DFT
        /// of `src[q + j s]` (`j` in `0..8`) to `dst[q + r s]`, two neighbouring `q` per vector, with no
        /// twiddle table. `s` a power of two and at least 2.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix8_last<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            assert!(s >= 2 && s.is_multiple_of(2) && src.len() >= 8 * s && dst.len() >= 8 * s);
            // SAFETY: both slices hold `8 * s` values (asserted) and are distinct (one is `&mut`).
            unsafe { radix8_last_raw::<SCALE>(src.as_ptr(), dst.as_mut_ptr(), s, inverse, k) }
        }

        /// `radix8_last` in place in `x` (D136): each group of eight reads all its inputs before it writes
        /// its outputs to the same eight places.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix8_last_in_place<const SCALE: bool>(x: &mut [Complex], s: usize, inverse: bool, k: f64) {
            assert!(s >= 2 && s.is_multiple_of(2) && x.len() >= 8 * s);
            let p = x.as_mut_ptr();
            // SAFETY: `x` holds `8 * s` values (asserted); `p` is the one pointer to it used for both.
            unsafe { radix8_last_raw::<SCALE>(p, p, s, inverse, k) }
        }

        /// The loop of `radix8_last`.
        ///
        /// # Safety
        /// The CPU must support the target features; `s` is even and at least 2; `sp` is valid for reads
        /// and `dp` for writes of `8 * s` values; the two are equal or the ranges do not overlap (each
        /// group of eight loads all its inputs, `dft8` takes them as one array, before it stores).
        #[inline]
        #[target_feature(enable = $features)]
        unsafe fn radix8_last_raw<const SCALE: bool>(sp: *const Complex, dp: *mut Complex, s: usize, inverse: bool, k: f64) {
            let kv = _mm256_set1_pd(k);
            for q in (0..s).step_by(2) {
                // SAFETY: `q + 1 < s`, so every index `q + j s + 1` is below `8 * s`, the guaranteed length.
                unsafe {
                    let o = dft8(std::array::from_fn(|j| load(sp.add(q + j * s))), inverse);
                    for (r, v) in o.into_iter().enumerate() {
                        store(dp.add(q + r * s), scale_if::<SCALE>(v, kv));
                    }
                }
            }
        }

        /// The last stage of `radix16_stage`, where `n = 16` and every twiddle factor is 1: the
        /// 16-point DFT of `src[q + j s]` (`j` in `0..16`) to `dst[q + r s]`, two neighbouring `q` per
        /// vector, in the arithmetic order of `radix16_stage`. `s` a power of two and at least 2.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix16_last<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
            const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
            let kv = _mm256_set1_pd(k);
            assert!(s >= 2 && s.is_multiple_of(2) && src.len() >= 16 * s && dst.len() >= 16 * s);
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
            let mc = |z: __m256d, cr: f64, ci: f64| mul(z, _mm256_set1_pd(cr), _mm256_set1_pd(sg * ci));
            for q in (0..s).step_by(2) {
                // the even outputs, then the odd ones, so that only eight vectors are alive at a time
                // SAFETY: `q + 1 < s`, so every index `q + j s + 1` is below `16 * s`, the asserted length.
                let x = |j: usize| unsafe { load(sp.add(q + j * s)) };
                // SAFETY: `q + rr s + 1 < 16 * s`, the asserted length, for `rr < 16`.
                let put = |rr: usize, v: __m256d| unsafe { store(dp.add(q + rr * s), scale_if::<SCALE>(v, kv)) };
                let even = dft8(std::array::from_fn(|j| _mm256_add_pd(x(j), x(j + 8))), inverse);
                for (i, v) in even.into_iter().enumerate() {
                    put(2 * i, v);
                }
                // the odd half reads the input again (from the cache) through a pointer the optimiser cannot
                // follow, rather than keeping the loads of the even half alive across it, which spilled them
                let sp2 = std::hint::black_box(sp);
                // SAFETY: as `x` above.
                let x = |j: usize| unsafe { load(sp2.add(q + j * s)) };
                let odd = dft8(
                    std::array::from_fn(|j| {
                        let d = _mm256_sub_pd(x(j), x(j + 8));
                        // times exp(-+2 pi i j / 16), as in `radix16_stage`
                        match j {
                            0 => d,
                            1 => mc(d, C1, S1),
                            2 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                            3 => mc(d, S1, C1),
                            4 => mul_j(d, inverse),
                            5 => mc(d, -S1, C1),
                            6 => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                            _ => mc(d, -C1, S1),
                        }
                    }),
                    inverse,
                );
                for (i, v) in odd.into_iter().enumerate() {
                    put(2 * i + 1, v);
                }
            }
        }

        /// The middle stages of `radix16_stage` (`n > 16`, `s` a power of two and at least 2), in the loop
        /// order of the C++ OTFFT's stage (D144): for each `p` its sixteen twiddle factors once, then the
        /// butterflies `q`, `q + 1` per step in a plain loop, the even outputs and then the odd ones as in
        /// `radix16_last`, with no tiles and no arrays of vectors. Same arithmetic as `radix16_stage`.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix16_mid<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
            const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
            let kv = _mm256_set1_pd(k);
            let total = twiddle.len(); // the length of the plan
            assert!(s >= 2 && s.is_power_of_two() && n > 16 && n * s == total);
            assert!(src.len() >= total && dst.len() >= total);
            let (step, span, m) = (total / n, total / 16, n / 16);
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
            let mc = |z: __m256d, cr: f64, ci: f64| mul(z, _mm256_set1_pd(cr), _mm256_set1_pd(sg * ci));
            for p in 0..m {
                // `rr * p * step < 16 * m * step = total`
                let w: [Complex; 16] = std::array::from_fn(|rr| {
                    let w = twiddle[rr * p * step];
                    if inverse { w.conj() } else { w }
                });
                let tw = |rr: usize, v: __m256d| {
                    let w = std::hint::black_box(&w)[rr];
                    scale_if::<SCALE>(mul(v, _mm256_set1_pd(w.re), _mm256_set1_pd(w.im)), kv)
                };
                for q in (0..s).step_by(2) {
                    let (t, out) = (p * s + q, q + s * 16 * p); // `t + 1 < m * s = span`
                    // SAFETY: `j * span + t + 1 < 16 * span = total`, the asserted length of `src`.
                    let x = |j: usize| unsafe { load(sp.add(j * span + t)) };
                    // SAFETY: `out + s * rr + 1 < s * 16 * (p + 1) <= total`, the asserted length of `dst`.
                    let put = |rr: usize, v: __m256d| unsafe { store(dp.add(out + s * rr), tw(rr, v)) };
                    let even = dft8(std::array::from_fn(|j| _mm256_add_pd(x(j), x(j + 8))), inverse);
                    for (i, v) in even.into_iter().enumerate() {
                        put(2 * i, v);
                    }
                    // the odd half reads the input again, as in `radix16_last`
                    let sp2 = std::hint::black_box(sp);
                    // SAFETY: as `x` above.
                    let x = |j: usize| unsafe { load(sp2.add(j * span + t)) };
                    let odd = dft8(
                        std::array::from_fn(|j| {
                            let d = _mm256_sub_pd(x(j), x(j + 8));
                            // times exp(-+2 pi i j / 16), as in `radix16_stage`
                            match j {
                                0 => d,
                                1 => mc(d, C1, S1),
                                2 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                                3 => mc(d, S1, C1),
                                4 => mul_j(d, inverse),
                                5 => mc(d, -S1, C1),
                                6 => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                                _ => mc(d, -C1, S1),
                            }
                        }),
                        inverse,
                    );
                    for (i, v) in odd.into_iter().enumerate() {
                        put(2 * i + 1, v);
                    }
                }
            }
        }

        /// Multiplication of both values of `z` by the real `k`, as `Complex::scale`.
        #[inline]
        #[target_feature(enable = $features)]
        fn scale(z: __m256d, k: __m256d) -> __m256d {
            _mm256_mul_pd(z, k)
        }

        /// `scale` in a stage that scales its outputs, `z` itself otherwise.
        #[inline]
        #[target_feature(enable = $features)]
        fn scale_if<const SCALE: bool>(z: __m256d, k: __m256d) -> __m256d {
            if SCALE { scale(z, k) } else { z }
        }

        /// The twiddle factors of two neighbouring butterflies, `w0` in the low lane and `w1` in the
        /// high lane, as the real and imaginary parts that `mul` takes; conjugated for the inverse.
        #[inline]
        #[target_feature(enable = $features)]
        fn twiddle_pair(w0: Complex, w1: Complex, inverse: bool) -> (__m256d, __m256d) {
            // [re0, im0, re1, im1], then the real parts and the imaginary parts doubled
            let v = _mm256_set_m128d(_mm_set_pd(w1.im, w1.re), _mm_set_pd(w0.im, w0.re));
            let wr = _mm256_permute_pd::<0b0000>(v);
            let wi = _mm256_permute_pd::<0b1111>(v);
            // the inverse conjugates: the sign of the imaginary part flips (as `Complex::conj`)
            let wi = if inverse { _mm256_xor_pd(wi, _mm256_set1_pd(-0.0)) } else { wi };
            (wr, wi)
        }

        /// Complex conjugate of both values of `z`, as `Complex::conj`.
        #[inline]
        #[target_feature(enable = $features)]
        fn conj(z: __m256d) -> __m256d {
            _mm256_xor_pd(z, _mm256_set_pd(-0.0, 0.0, -0.0, 0.0))
        }

        /// The two halves of `z` exchanged: `[a, b]` to `[b, a]`, with `vperm2f128` (D141). Written as
        /// inline assembly because LLVM turns `_mm256_permute2f128_pd::<0x01>(z, z)` into `vpermpd`, which
        /// on Zen 2 takes two micro-ops and twice the latency; the C++ OTFFT's build has `vperm2f128`.
        #[inline]
        #[target_feature(enable = $features)]
        fn swap_halves(z: __m256d) -> __m256d {
            let r: __m256d;
            // SAFETY: `vperm2f128` is an AVX instruction, which the target features of this function
            // include; it reads and writes the two named registers only (no memory, stack or flags).
            unsafe {
                std::arch::asm!(
                    "vperm2f128 {r}, {z}, {z}, 1",
                    r = lateout(ymm_reg) r,
                    z = in(ymm_reg) z,
                    options(pure, nomem, nostack, preserves_flags),
                );
            }
            r
        }

        /// The pairs of bins `k` and `k + 1` of the split of `RealFft::process_fwd`, for `k = ks.start,
        /// ks.start + 2, ...` (`ks.start` odd) while `k + 1 < ks.end` and `2k + 3 <= m` (so that the two
        /// vectors at `k` and at `m - k - 1` do not overlap), with `m = n / 2`: the four values `X[k]`,
        /// `X[k+1]`, `X[m-k]`, `X[m-k-1]` and the conjugate mirrors of the bins `k`, `k+1`, `m-k`,
        /// `m-k-1`. `y[0..m]` holds the complex transform `Z` of the pairs; `u` has `m / 2 + 1` entries
        /// `(1 + i w^k) / 2` (D122). Returns the next `k`, where the scalar code goes on. Same operations
        /// and order as the scalar split. It reads and writes only the indices `k`, `m - k`, `m + k` and
        /// `n - k` of the bins it does, so calls for disjoint ranges below `m / 2 + 1` touch disjoint
        /// values (D106). `SCALED`: the bins are multiplied by `f` (the caller passes `f != 1.0`, D139).
        ///
        /// # Safety
        /// The CPU must support the target features; `yp` points to `n` values that nothing else reads
        /// or writes at the indices of the bins of `ks` during the call.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn real_split_fwd_pairs<const SCALED: bool>(
            yp: *mut Complex,
            n: usize,
            u: &[Complex],
            f: f64,
            ks: std::ops::Range<usize>,
        ) -> usize {
            assert!(n >= 2 && n.is_multiple_of(2) && u.len() == n / 4 + 1 && ks.start % 2 == 1);
            let m = n / 2;
            let fv = _mm256_set1_pd(f);
            let up = u.as_ptr();
            let mut k = ks.start;
            // the loop bound once (D139): `2k + 3 <= m` and `k + 1 < ks.end` is `k < stop`
            let stop = if m >= 3 && ks.end >= 2 { ((m - 3) / 2).min(ks.end - 2) + 1 } else { 0 };
            while k < stop {
                // Indices: `k + 2 <= m - k - 1 < m`; the loads and stores at `k`, `m - k - 1`,
                // `m + k` (up to `m + k + 1 < n`) and `n - k - 1` (from `n - k - 1 > m`) are below
                // `n`; the loads of `u` at `k` and `k + 1 <= m / 2` are below `m / 2 + 1`.
                // SAFETY: in bounds by the assertion on the lengths and the loop condition; no other
                // access to these indices by the caller's guarantee.
                unsafe {
                    let a = load(yp.add(k));
                    let b = conj(swap_halves(load(yp.add(m - k - 1)))); // conj [y[m-k], y[m-k-1]]
                    let w = load(up.add(k)); // [u[k], u[k+1]]
                    let c = mul(_mm256_sub_pd(a, b), _mm256_movedup_pd(w), _mm256_permute_pd::<0b1111>(w));
                    let (mut lo, mut hi) = (_mm256_sub_pd(a, c), conj(_mm256_add_pd(b, c)));
                    if SCALED {
                        (lo, hi) = (_mm256_mul_pd(lo, fv), _mm256_mul_pd(hi, fv));
                    }
                    store(yp.add(k), lo);
                    store(yp.add(m - k - 1), swap_halves(hi));
                    store(yp.add(n - k - 1), swap_halves(conj(lo)));
                    store(yp.add(m + k), conj(hi));
                }
                k += 2;
            }
            k
        }

        /// The split of `RealFft::process_inv` for the pairs of bins `k` and `k + 1` for `k = 0, 2, ...`
        /// of a piece of the lower half: `lo[k] = ((lo[k] + hi[k]) + i (lo[k] - hi[k]) conj(w[k])) * f`,
        /// as the scalar code, where `hi` is the same piece of the upper half and `w` of the twiddle
        /// table (D106: one piece per thread). The three have the same even length.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn real_split_inv(lo: &mut [Complex], hi: &[Complex], twiddle: &[Complex], f: f64) {
            let len = lo.len();
            assert!(len.is_multiple_of(2) && hi.len() == len && twiddle.len() == len);
            let fv = _mm256_set1_pd(f);
            let (lp, hp) = (lo.as_mut_ptr(), hi.as_ptr());
            let tp = twiddle.as_ptr();
            for k in (0..len).step_by(2) {
                // `len` is even, so `k + 1 < len`: every load and the store are inside the three slices.
                // SAFETY: in bounds by the assertion on the lengths.
                unsafe {
                    let (a, b) = (load(lp.add(k)), load(hp.add(k)));
                    let w = load(tp.add(k));
                    let wi = _mm256_xor_pd(_mm256_permute_pd::<0b1111>(w), _mm256_set1_pd(-0.0)); // conj
                    let (s, d) = (_mm256_add_pd(a, b), mul(_mm256_sub_pd(a, b), _mm256_movedup_pd(w), wi));
                    store(lp.add(k), _mm256_mul_pd(_mm256_add_pd(s, mul_j(d, true)), fv));
                }
            }
        }

        /// The AVX2 form of `ComplexFft::radix8_stage`: current length `n` (at least 8), stride `s`, a
        /// power of two. Same tiles as the scalar stage, in pairs of butterflies `t` and `t + 1` (`t`
        /// even). With `s >= 2` the two share `p`, the twiddle factors and neighbouring outputs. With
        /// `s = 1` (the first stage, `n` at least 16) they are `p = t` and `p = t + 1`: each lane has its
        /// own twiddle factor, and the two lanes go to outputs that are 8 elements apart.
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix8_stage<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            let kv = _mm256_set1_pd(k);
            const TILE: usize = 8;
            let total = twiddle.len(); // the length of the plan
            assert!(s.is_power_of_two() && n >= 8 && n * s == total && total >= 16);
            assert!(src.len() >= total && dst.len() >= total);
            let step = total / n;
            let span = total / 8; // distance of the input streams, and number of butterflies; even
            let shift = s.trailing_zeros();
            let len = TILE.min(span); // even, divides `span`
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let zero = _mm256_setzero_pd();
            let mut a = [[zero; TILE / 2]; 4];
            let mut b = [[zero; TILE / 2]; 4];
            for t0 in (0..span).step_by(len) {
                for j in 0..4 {
                    for u in 0..len / 2 {
                        // Indices are below `8 * span = total`: `t0 + 2 * u + 1 < span`, `j + 4 < 8`.
                        // SAFETY: in bounds by the assertion on the lengths, see above.
                        let (x, y) = unsafe {
                            (
                                load(sp.add(j * span + t0 + 2 * u)),
                                load(sp.add((j + 4) * span + t0 + 2 * u)),
                            )
                        };
                        let d = _mm256_sub_pd(x, y);
                        a[j][u] = _mm256_add_pd(x, y);
                        // times exp(-+2 pi i j / 8): 1, (1 -+ i)/sqrt 2, -+i, (-1 -+ i)/sqrt 2
                        b[j][u] = match j {
                            0 => d,
                            1 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                            2 => mul_j(d, inverse),
                            _ => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                        };
                    }
                }
                for u in 0..len / 2 {
                    let t = t0 + 2 * u;
                    let (p, q) = (t >> shift, t & (s - 1)); // `q` is even and `q + 1 < s`
                    let even = dft4(a[0][u], a[1][u], a[2][u], a[3][u], inverse);
                    let odd = dft4(b[0][u], b[1][u], b[2][u], b[3][u], inverse);
                    let out = q + s * 8 * p;
                    for i in 0..4 {
                        if s == 1 {
                            // `p = t` and `q = 0`; `step` is 1. `span` is even, so `t + 1 < span`.
                            let tw = |rr: usize| twiddle_pair(twiddle[rr * t], twiddle[rr * (t + 1)], inverse);
                            let ((ar, ai), (br, bi)) = (tw(2 * i), tw(2 * i + 1));
                            let e = scale_if::<SCALE>(mul(even[i], ar, ai), kv);
                            let o = scale_if::<SCALE>(mul(odd[i], br, bi), kv);
                            // SAFETY: `8 * (t + 1) + 2 * i + 1 < 8 * span = total`.
                            unsafe {
                                // low lanes: outputs `2i` and `2i + 1` of `t`; high lanes: of `t + 1`
                                store(dp.add(8 * t + 2 * i), _mm256_permute2f128_pd::<0x20>(e, o));
                                store(dp.add(8 * (t + 1) + 2 * i), _mm256_permute2f128_pd::<0x31>(e, o));
                            }
                            continue;
                        }
                        for (rr, v) in [(2 * i, even[i]), (2 * i + 1, odd[i])] {
                            let w = twiddle[rr * p * step];
                            let w = if inverse { w.conj() } else { w };
                            // SAFETY: `out + s * rr + 1 < s * 8 * (p + 1) <= s * n = total`.
                            unsafe {
                                store(
                                    dp.add(out + s * rr),
                                    scale_if::<SCALE>(
                                        mul(v, _mm256_set1_pd(w.re), _mm256_set1_pd(w.im)),
                                        kv,
                                    ),
                                )
                            };
                        }
                    }
                }
            }
        }

        /// The 8-point DFT of `u`, in the order of the `dft8` closure of the scalar `radix16_stage`.
        #[inline]
        #[target_feature(enable = $features)]
        fn dft8(u: [__m256d; 8], inverse: bool) -> [__m256d; 8] {
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let a: [__m256d; 4] = std::array::from_fn(|j| _mm256_add_pd(u[j], u[j + 4]));
            let d: [__m256d; 4] = std::array::from_fn(|j| _mm256_sub_pd(u[j], u[j + 4]));
            let b1 = scale(_mm256_add_pd(d[1], mul_j(d[1], inverse)), r);
            let b3 = scale(_mm256_sub_pd(mul_j(d[3], inverse), d[3]), r);
            let even = dft4(a[0], a[1], a[2], a[3], inverse);
            let odd = dft4(d[0], b1, mul_j(d[2], inverse), b3, inverse);
            [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
        }

        /// The AVX2 form of `ComplexFft::dit8_stage` (decimation in time): current length `n` (at
        /// least 8), stride `s`, both powers of two, and a plan of at least 16 values. The inputs are
        /// multiplied by the twiddle factors, then the 8-point DFT follows. As `dit4_stage`: with
        /// `s >= 2` two neighbouring `q` share `p` and the twiddle factors; with `s = 1` (the last
        /// stage) one vector holds the butterflies `p` and `p + 1`, each lane with its own twiddle
        /// factors, and the outputs `p + r m` and `p + 1 + r m` are neighbours.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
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
            assert!(n >= 8 && n.is_power_of_two() && s.is_power_of_two() && n * s == total && total >= 16);
            assert!(src.len() >= total && dst.len() >= total);
            let kv = _mm256_set1_pd(k);
            let m = n / 8; // even when `s = 1`, since then `n >= 16`
            let step = total / n;
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            if s == 1 {
                for p in (0..m).step_by(2) {
                    // SAFETY: `p + 1 < m`, so the loads (`8 * p + 15 < 8 * m = total`) and the
                    // stores (`p + 1 + 7 * m < 8 * m`) are inside the asserted lengths.
                    let x: [__m256d; 8] = unsafe { std::array::from_fn(|i| load(sp.add(8 * p + 2 * i))) };
                    // `x[i]` holds the inputs `2i` and `2i + 1` of `p` for `i < 4`, of `p + 1` above
                    let u: [__m256d; 8] = std::array::from_fn(|j| {
                        let (lo, hi) = (x[j / 2], x[j / 2 + 4]);
                        let v = if j % 2 == 0 {
                            _mm256_permute2f128_pd::<0x20>(lo, hi)
                        } else {
                            _mm256_permute2f128_pd::<0x31>(lo, hi)
                        };
                        let (wr, wi) = twiddle_pair(twiddle[j * p * step], twiddle[j * (p + 1) * step], inverse);
                        mul(v, wr, wi)
                    });
                    for (r, v) in dft8(u, inverse).into_iter().enumerate() {
                        // SAFETY: see above.
                        unsafe { store(dp.add(p + r * m), scale_if::<SCALE>(v, kv)) };
                    }
                }
                return;
            }
            for p in 0..m {
                let tw: [(__m256d, __m256d); 8] = std::array::from_fn(|j| {
                    let w = twiddle[j * p * step];
                    let w = if inverse { w.conj() } else { w };
                    (_mm256_set1_pd(w.re), _mm256_set1_pd(w.im))
                });
                for q in (0..s).step_by(2) {
                    // Indices are below `s * n = total`: `q + 1 < s`, `8 * p + 7 < n`.
                    // SAFETY: in bounds by the assertion on the lengths, see above.
                    unsafe {
                        let u: [__m256d; 8] = std::array::from_fn(|j| {
                            mul(load(sp.add(q + s * (8 * p + j))), tw[j].0, tw[j].1)
                        });
                        for (r, v) in dft8(u, inverse).into_iter().enumerate() {
                            store(dp.add(q + s * (p + r * m)), scale_if::<SCALE>(v, kv));
                        }
                    }
                }
            }
        }

        /// The 16-point DFT of `u`, in the order of the scalar `dit16_stage`: two 8-point DFTs, of the
        /// sums `u[j] + u[j + 8]` and of the differences times `exp(-+2 pi i j / 16)`.
        #[inline]
        #[target_feature(enable = $features)]
        fn dft16(u: [__m256d; 16], inverse: bool) -> [__m256d; 16] {
            const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
            const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
            let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            // multiplication by `cr + i * sg * ci`
            let mc = |z: __m256d, cr: f64, ci: f64| mul(z, _mm256_set1_pd(cr), _mm256_set1_pd(sg * ci));
            let a: [__m256d; 8] = std::array::from_fn(|j| _mm256_add_pd(u[j], u[j + 8]));
            let b: [__m256d; 8] = std::array::from_fn(|j| {
                let d = _mm256_sub_pd(u[j], u[j + 8]);
                match j {
                    0 => d,
                    1 => mc(d, C1, S1),
                    2 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                    3 => mc(d, S1, C1),
                    4 => mul_j(d, inverse),
                    5 => mc(d, -S1, C1),
                    6 => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                    _ => mc(d, -C1, S1),
                }
            });
            let (even, odd) = (dft8(a, inverse), dft8(b, inverse));
            std::array::from_fn(|i| if i % 2 == 0 { even[i / 2] } else { odd[i / 2] })
        }

        /// The AVX2 form of `ComplexFft::dit16_stage` (decimation in time): current length `n` (at
        /// least 16), stride `s`, both powers of two, and a plan of at least 32 values. The inputs
        /// are multiplied by the twiddle factors, then the 16-point DFT follows. As `dit8_stage`:
        /// with `s >= 2` two neighbouring `q` share `p` and the twiddle factors; with `s = 1` (the
        /// last stage) one vector holds the butterflies `p` and `p + 1`, each lane with its own
        /// twiddle factors, and the outputs `p + r m` and `p + 1 + r m` are neighbours.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[target_feature(enable = $features)]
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
            assert!(n >= 16 && n.is_power_of_two() && s.is_power_of_two() && n * s == total && total >= 32);
            assert!(src.len() >= total && dst.len() >= total);
            let kv = _mm256_set1_pd(k);
            let m = n / 16; // even when `s = 1`, since then `n >= 32`
            let step = total / n;
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            if s == 1 {
                for p in (0..m).step_by(2) {
                    // SAFETY: `p + 1 < m`, so the loads (`16 * p + 31 < 16 * m = total`) and the
                    // stores (`p + 1 + 15 * m < 16 * m`) are inside the asserted lengths.
                    let x: [__m256d; 16] = unsafe { std::array::from_fn(|i| load(sp.add(16 * p + 2 * i))) };
                    // `x[i]` holds the inputs `2i` and `2i + 1` of `p` for `i < 8`, of `p + 1` above
                    let u: [__m256d; 16] = std::array::from_fn(|j| {
                        let (lo, hi) = (x[j / 2], x[j / 2 + 8]);
                        let v = if j % 2 == 0 {
                            _mm256_permute2f128_pd::<0x20>(lo, hi)
                        } else {
                            _mm256_permute2f128_pd::<0x31>(lo, hi)
                        };
                        let (wr, wi) = twiddle_pair(twiddle[j * p * step], twiddle[j * (p + 1) * step], inverse);
                        mul(v, wr, wi)
                    });
                    for (r, v) in dft16(u, inverse).into_iter().enumerate() {
                        // SAFETY: see above.
                        unsafe { store(dp.add(p + r * m), scale_if::<SCALE>(v, kv)) };
                    }
                }
                return;
            }
            for p in 0..m {
                let tw: [(__m256d, __m256d); 16] = std::array::from_fn(|j| {
                    let w = twiddle[j * p * step];
                    let w = if inverse { w.conj() } else { w };
                    (_mm256_set1_pd(w.re), _mm256_set1_pd(w.im))
                });
                for q in (0..s).step_by(2) {
                    // Indices are below `s * n = total`: `q + 1 < s`, `16 * p + 15 < n`.
                    // SAFETY: in bounds by the assertion on the lengths, see above.
                    unsafe {
                        let u: [__m256d; 16] = std::array::from_fn(|j| {
                            mul(load(sp.add(q + s * (16 * p + j))), tw[j].0, tw[j].1)
                        });
                        for (r, v) in dft16(u, inverse).into_iter().enumerate() {
                            store(dp.add(q + s * (p + r * m)), scale_if::<SCALE>(v, kv));
                        }
                    }
                }
            }
        }

        /// The AVX2 form of `ComplexFft::radix16_stage`: current length `n` (at least 16), stride `s`,
        /// with `s` a power of two and at least 2, so that the butterflies `t` and `t + 1` (`t` even)
        /// share `p` and the twiddle factors. Same tiles as the scalar stage, in pairs.
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn radix16_stage<const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            let kv = _mm256_set1_pd(k);
            const TILE: usize = 8;
            const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
            const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
            let total = twiddle.len(); // the length of the plan
            assert!(s >= 2 && s.is_power_of_two() && n >= 16 && n * s == total);
            assert!(src.len() >= total && dst.len() >= total);
            let step = total / n;
            let span = total / 16; // distance of the input streams, and number of butterflies; even
            let shift = s.trailing_zeros();
            let len = TILE.min(span); // even, divides `span`
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let r = _mm256_set1_pd(std::f64::consts::FRAC_1_SQRT_2);
            let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
            // multiplication by `cr + i * sg * ci`
            let mc = |z: __m256d, cr: f64, ci: f64| mul(z, _mm256_set1_pd(cr), _mm256_set1_pd(sg * ci));
            let zero = _mm256_setzero_pd();
            let mut a = [[zero; TILE / 2]; 8];
            let mut b = [[zero; TILE / 2]; 8];
            for t0 in (0..span).step_by(len) {
                for j in 0..8 {
                    for u in 0..len / 2 {
                        // Indices are below `16 * span = total`: `t0 + 2 * u + 1 < span`, `j + 8 < 16`.
                        // SAFETY: in bounds by the assertion on the lengths, see above.
                        let (x, y) = unsafe {
                            (
                                load(sp.add(j * span + t0 + 2 * u)),
                                load(sp.add((j + 8) * span + t0 + 2 * u)),
                            )
                        };
                        let d = _mm256_sub_pd(x, y);
                        a[j][u] = _mm256_add_pd(x, y);
                        // times exp(-+2 pi i j / 16)
                        b[j][u] = match j {
                            0 => d,
                            1 => mc(d, C1, S1),
                            2 => scale(_mm256_add_pd(d, mul_j(d, inverse)), r),
                            3 => mc(d, S1, C1),
                            4 => mul_j(d, inverse),
                            5 => mc(d, -S1, C1),
                            6 => scale(_mm256_sub_pd(mul_j(d, inverse), d), r),
                            _ => mc(d, -C1, S1),
                        };
                    }
                }
                for u in 0..len / 2 {
                    let t = t0 + 2 * u;
                    let (p, q) = (t >> shift, t & (s - 1)); // `q` is even and `q + 1 < s`
                    let even = dft8(std::array::from_fn(|j| a[j][u]), inverse);
                    let odd = dft8(std::array::from_fn(|j| b[j][u]), inverse);
                    let out = q + s * 16 * p;
                    for i in 0..8 {
                        for (rr, v) in [(2 * i, even[i]), (2 * i + 1, odd[i])] {
                            let w = twiddle[rr * p * step];
                            let w = if inverse { w.conj() } else { w };
                            // SAFETY: `out + s * rr + 1 < s * 16 * (p + 1) <= s * n = total`.
                            unsafe {
                                store(
                                    dp.add(out + s * rr),
                                    scale_if::<SCALE>(
                                        mul(v, _mm256_set1_pd(w.re), _mm256_set1_pd(w.im)),
                                        kv,
                                    ),
                                )
                            };
                        }
                    }
                }
            }
        }

        /// The DFT of `R` values (2, 3, 4, 5 or 7) in two lanes: the same additions and products in
        /// the same order as `mixed::dft`, so `plain` gives the scalar bits.
        #[inline]
        #[target_feature(enable = $features)]
        fn mixed_dft<const R: usize>(a: [__m256d; R], inverse: bool) -> [__m256d; R] {
            let mut out = [_mm256_setzero_pd(); R];
            match R {
                2 => {
                    out[0] = _mm256_add_pd(a[0], a[1]);
                    out[1] = _mm256_sub_pd(a[0], a[1]);
                }
                4 => out.copy_from_slice(&dft4(a[0], a[1], a[2], a[3], inverse)),
                8 => {
                    // the arithmetic of `small::dft8`: two 4-point DFTs, the odd one's factors
                    let e = dft4(a[0], a[2], a[4], a[6], inverse);
                    let o = dft4(a[1], a[3], a[5], a[7], inverse);
                    let w = |w: Complex| {
                        let w = if inverse { w.conj() } else { w };
                        (_mm256_set1_pd(w.re), _mm256_set1_pd(w.im))
                    };
                    let (w1r, w1i) = w(crate::small::W16[2]);
                    let (w3r, w3i) = w(crate::small::W16[6]);
                    let o = [o[0], mul(o[1], w1r, w1i), mul_j(o[2], inverse), mul(o[3], w3r, w3i)];
                    for i in 0..4 {
                        out[i] = _mm256_add_pd(e[i], o[i]);
                        out[i + 4] = _mm256_sub_pd(e[i], o[i]);
                    }
                }
                _ => {
                    let h = R / 2;
                    let (cos, sin) = crate::mixed::trig(R);
                    let mut sum = [_mm256_setzero_pd(); 3];
                    let mut dif = [_mm256_setzero_pd(); 3];
                    let mut x0 = a[0];
                    unroll_h!(h, j, {
                        sum[j] = _mm256_add_pd(a[j + 1], a[R - 1 - j]);
                        dif[j] = _mm256_sub_pd(a[j + 1], a[R - 1 - j]);
                        x0 = _mm256_add_pd(x0, sum[j]);
                    });
                    out[0] = x0;
                    unroll_h!(h, mm, {
                        let m = mm + 1;
                        let (mut t, mut u) = (a[0], _mm256_setzero_pd());
                        unroll_h!(h, jj, {
                            let j = jj + 1;
                            let idx = (j * m) % R;
                            let (c, sg) = if idx <= h { (cos[idx - 1], sin[idx - 1]) } else { (cos[R - idx - 1], -sin[R - idx - 1]) };
                            t = _mm256_add_pd(t, _mm256_mul_pd(sum[j - 1], _mm256_set1_pd(c)));
                            u = _mm256_add_pd(u, _mm256_mul_pd(dif[j - 1], _mm256_set1_pd(sg)));
                        });
                        let u = mul_j(u, inverse);
                        out[m] = _mm256_add_pd(t, u);
                        out[R - m] = _mm256_sub_pd(t, u);
                    });
                }
            }
            out
        }

        /// The AVX2 form of `mixed::stage` for the radix `R`: two values `q`, `q + 1` per register
        /// where `s` has pairs, and the scalar butterfly for the last `q` of an odd `s`. `s` is at
        /// least 2 (the stage with `s = 1` is scalar).
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[allow(clippy::too_many_arguments, dead_code)]
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn mixed_stage<const R: usize, const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            inverse: bool,
            k: f64,
        ) {
            // the direction is a constant in the loops: no sign masks or blends in them
            // SAFETY: the caller has checked the CPU features of this function.
            unsafe {
                if inverse {
                    mixed_stage_dir::<R, SCALE, true>(src, dst, twiddle, n, s, k)
                } else {
                    mixed_stage_dir::<R, SCALE, false>(src, dst, twiddle, n, s, k)
                }
            }
        }

        #[allow(clippy::too_many_arguments, dead_code)]
        #[target_feature(enable = $features)]
        unsafe fn mixed_stage_dir<const R: usize, const SCALE: bool, const INV: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            s: usize,
            k: f64,
        ) {
            let inverse = INV;
            assert!(s >= 2 && n.is_multiple_of(R) && twiddle.len().is_multiple_of(n));
            assert!(src.len() >= n * s && dst.len() >= n * s);
            let m = n / R;
            let step = twiddle.len() / n; // twiddle index of `exp(-2 pi i / n)`
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let kv = _mm256_set1_pd(k);
            let pairs = s & !1;
            for p in 0..m {
                let mut w = [Complex::new(1.0, 0.0); R];
                for (t, v) in w.iter_mut().enumerate().skip(1) {
                    *v = if inverse { twiddle[t * p * step].conj() } else { twiddle[t * p * step] };
                }
                for q in (0..pairs).step_by(2) {
                    // Indices are below `s * n`: `q + 1 < s`, `p + j * m < n`, `R * p + t < n`.
                    // SAFETY: in bounds by the assertion on the lengths, see above.
                    let a: [__m256d; R] = std::array::from_fn(|j| unsafe { load(sp.add(q + s * (p + j * m))) });
                    let y = mixed_dft::<R>(a, inverse);
                    for (t, v) in y.into_iter().enumerate() {
                        let v = if p == 0 || t == 0 {
                            v
                        } else {
                            mul(v, _mm256_set1_pd(w[t].re), _mm256_set1_pd(w[t].im))
                        };
                        let v = if SCALE { _mm256_mul_pd(v, kv) } else { v };
                        // SAFETY: `q + 1 < s`, `R * p + t < n`, so the index is below `n * s`.
                        unsafe { store(dp.add(q + s * (R * p + t)), v) };
                    }
                }
                if pairs < s {
                    // the last value of an odd `s`: scalar, same butterfly
                    let q = pairs;
                    let a: [Complex; R] = std::array::from_fn(|j| src[q + s * (p + j * m)]);
                    let y = if inverse { crate::mixed::dft::<Complex, R, true>(a) } else { crate::mixed::dft::<Complex, R, false>(a) };
                    for (t, v) in y.iter().enumerate() {
                        let out = if p == 0 || t == 0 { *v } else { *v * w[t] };
                        dst[q + s * (R * p + t)] = crate::scale_if::<SCALE>(out, k);
                    }
                }
            }
        }

        /// The AVX2 form of the first mixed-radix stage (`s = 1`) for the radix `R`: two values `p`,
        /// `p + 1` per register (the inputs `p + j * m` are adjacent in `p`), each lane with its own
        /// twiddle factors; the two results go to `R * p + t` and `R * (p + 1) + t` with two 128-bit
        /// stores. `p = 0` (no twiddle factor) and the last `p` of an odd `m` use the scalar butterfly.
        ///
        /// # Safety
        /// The CPU must support AVX2.
        #[allow(clippy::too_many_arguments, dead_code)]
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn mixed_first<const R: usize, const SCALE: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            inverse: bool,
            k: f64,
        ) {
            // the direction is a constant in the loop: no sign masks or blends in it
            // SAFETY: the caller has checked the CPU features of this function.
            unsafe {
                if inverse {
                    mixed_first_dir::<R, SCALE, true>(src, dst, twiddle, n, k)
                } else {
                    mixed_first_dir::<R, SCALE, false>(src, dst, twiddle, n, k)
                }
            }
        }

        #[allow(clippy::too_many_arguments, dead_code)]
        #[target_feature(enable = $features)]
        unsafe fn mixed_first_dir<const R: usize, const SCALE: bool, const INV: bool>(
            src: &[Complex],
            dst: &mut [Complex],
            twiddle: &[Complex],
            n: usize,
            k: f64,
        ) {
            let inverse = INV;
            assert!(n.is_multiple_of(R) && twiddle.len().is_multiple_of(n));
            assert!(src.len() >= n && dst.len() >= n);
            let m = n / R;
            let step = twiddle.len() / n; // twiddle index of `exp(-2 pi i / n)`
            let (sp, dp) = (src.as_ptr(), dst.as_mut_ptr());
            let tp = twiddle.as_ptr();
            let kv = _mm256_set1_pd(k);
            let tw = |t: usize, p: usize| {
                let w = twiddle[t * p * step];
                if inverse { w.conj() } else { w }
            };
            let scalar = |dst: &mut [Complex], p: usize| {
                let a: [Complex; R] = std::array::from_fn(|j| src[p + j * m]);
                let y = if inverse { crate::mixed::dft::<Complex, R, true>(a) } else { crate::mixed::dft::<Complex, R, false>(a) };
                for (t, v) in y.iter().enumerate() {
                    let out = if p == 0 || t == 0 { *v } else { *v * tw(t, p) };
                    dst[R * p + t] = crate::scale_if::<SCALE>(out, k);
                }
            };
            scalar(dst, 0);
            let mut p = 1;
            while p + 1 < m {
                // `p + 1 < m`, `p + 1 + j * m < n`, `R * (p + 1) + t < n`.
                // SAFETY: in bounds by the assertion on the lengths, see above.
                let a: [__m256d; R] = std::array::from_fn(|j| unsafe { load(sp.add(p + j * m)) });
                let y = mixed_dft::<R>(a, inverse);
                for (t, v) in y.into_iter().enumerate() {
                    let v = if t == 0 {
                        v
                    } else {
                        // the factors of `p` and `p + 1` as one vector: two 128-bit loads (the table is
                        // indexed, so a bad index panics), then the real and imaginary parts doubled
                        // SAFETY: `t <= R - 1` and `p + 1 <= m - 1`, so the indices are at most
                        // `(R - 1) (m - 1) step < R m step = twiddle.len()`; a `Complex` is two `f64`.
                        let w = unsafe {
                            let (w0, w1) = (tp.add(t * p * step), tp.add(t * (p + 1) * step));
                            _mm256_set_m128d(_mm_loadu_pd(w1 as *const f64), _mm_loadu_pd(w0 as *const f64))
                        };
                        let wi = _mm256_permute_pd::<0b1111>(w);
                        // the conjugate for the inverse: the imaginary parts negated
                        let wi = if INV { _mm256_xor_pd(wi, _mm256_set1_pd(-0.0)) } else { wi };
                        mul(v, _mm256_movedup_pd(w), wi)
                    };
                    let v = if SCALE { _mm256_mul_pd(v, kv) } else { v };
                    // SAFETY: `R * p + t` and `R * (p + 1) + t` are below `n`; a `Complex` is two `f64`.
                    unsafe {
                        _mm_storeu_pd(dp.add(R * p + t) as *mut f64, _mm256_castpd256_pd128(v));
                        _mm_storeu_pd(dp.add(R * (p + 1) + t) as *mut f64, _mm256_extractf128_pd::<1>(v));
                    }
                }
                p += 2;
            }
            if p < m {
                scalar(dst, p);
            }
        }

        /// `w` of the plan's table as the pair that `mul` takes, conjugated for the inverse.
        #[inline]
        #[target_feature(enable = $features)]
        fn bcast(w: Complex, inverse: bool) -> (__m256d, __m256d) {
            let w = if inverse { w.conj() } else { w };
            (_mm256_set1_pd(w.re), _mm256_set1_pd(w.im))
        }

        /// The DFT of 8 vectors, each holding the same-index value of two independent signals: no
        /// shuffles (the lanes never meet). Radix 2 first, then two of 4, natural order.
        #[inline]
        #[target_feature(enable = $features)]
        fn lanes8(a: [__m256d; 8], twiddle: &[Complex], inverse: bool) -> [__m256d; 8] {
            let t = twiddle.len() / 8; // table index of `exp(-2 pi i / 8)`
            let mut b = [_mm256_setzero_pd(); 4];
            let mut c = [_mm256_setzero_pd(); 4];
            unroll!(4, j, {
                b[j] = _mm256_add_pd(a[j], a[j + 4]);
                let d = _mm256_sub_pd(a[j], a[j + 4]);
                c[j] = if j == 0 {
                    d
                } else if j == 2 {
                    mul_j(d, inverse)
                } else {
                    let (wr, wi) = bcast(twiddle[j * t], inverse);
                    mul(d, wr, wi)
                };
            });
            let (e, o) = (dft4(b[0], b[1], b[2], b[3], inverse), dft4(c[0], c[1], c[2], c[3], inverse));
            [e[0], o[0], e[1], o[1], e[2], o[2], e[3], o[3]]
        }

        /// The transform of `x` in place for `N` = 16 or 32 (`twiddle` the plan's table), written as
        /// four rows of `M = N / 4`: the 4-point DFTs down the columns (two columns per vector), the
        /// twiddle factors, then two lane-parallel DFTs of length `M` over the rows (a lane per row
        /// of a pair of rows, after exchanging the 128-bit halves). Every value stays in a register
        /// or on the stack and no stage reads memory but the twiddle table. The scale `k` is applied
        /// if `SCALE`. Not the arithmetic order of the stage classes: results differ in the last bits.
        ///
        /// # Safety
        /// The CPU must support the target features.
        #[allow(unused_assignments)] // `saved` is written by the first pair only
        #[target_feature(enable = $features)]
        pub(crate) unsafe fn small_dft<const N: usize, const M: usize, const HV: usize, const SCALE: bool>(
            x: &mut [Complex],
            twiddle: &[Complex],
            inverse: bool,
            k: f64,
        ) {
            assert!((N == 16 || N == 32) && M * 4 == N && HV * 2 == M && x.len() == N && twiddle.len() == N);
            let m = M; // length of a row
            let xp = x.as_mut_ptr();
            let kv = _mm256_set1_pd(k);
            let mut saved = [_mm256_setzero_pd(); M];
            unroll!(2, pair, {
                // lanes: row `2 pair` and row `2 pair + 1` of the 4 x M matrix `x[M r + c]`; the
                // columns are transformed again for each pair, so that only the vectors of one
                // pair are alive at a time
                let mut u = [_mm256_setzero_pd(); M];
                unroll_n!(HV, c, {
                    // SAFETY: the vector `r * HV + c` has the values `2 (r * HV + c)` and the next
                    // one, below `N` (`4 * HV * 2 = N`).
                    let o = unsafe {
                        dft4(
                            load(xp.add(2 * c)),
                            load(xp.add(2 * (HV + c))),
                            load(xp.add(2 * (2 * HV + c))),
                            load(xp.add(2 * (3 * HV + c))),
                            inverse,
                        )
                    };
                    // row `r` of the column pair `c` times the twiddle factors `exp(-+ 2 pi i r n2 / N)`
                    let row = |r: usize| {
                        if r == 0 {
                            o[0]
                        } else {
                            let (wr, wi) = twiddle_pair(twiddle[r * 2 * c], twiddle[r * (2 * c + 1)], inverse);
                            mul(o[r], wr, wi)
                        }
                    };
                    let (a, b) = (row(2 * pair), row(2 * pair + 1));
                    u[2 * c] = _mm256_permute2f128_pd::<0x20>(a, b);
                    u[2 * c + 1] = _mm256_permute2f128_pd::<0x31>(a, b);
                });
                let mut z = [_mm256_setzero_pd(); M]; // natural order
                match M {
                    4 => z.copy_from_slice(&dft4(u[0], u[1], u[2], u[3], inverse)),
                    8 => z.copy_from_slice(&lanes8(std::array::from_fn(|i| u[i]), twiddle, inverse)),
                    _ => unreachable!("N is 16 or 32"),
                }
                if pair == 0 {
                    // the input is still needed by the second pair: keep the outputs
                    saved = z;
                } else {
                    unroll_n!(m, k2, {
                        for (v, p) in [(saved[k2], 0), (z[k2], 1)] {
                            let v = if SCALE { _mm256_mul_pd(v, kv) } else { v };
                            // SAFETY: the output vector `2 k2 + p` is below `N / 2`, as `k2 < M`.
                            unsafe { store(xp.add(2 * (2 * k2 + p)), v) };
                        }
                    });
                }
            });
        }

        }
    };
}

/// Phase 2 of the two-phase transform for lengths that are not a power of two (D60, D61):
/// `out[r] = y[r] * hi[r k div m] * lo[r k mod m]` for `r` in `0..out.len()`, two values per vector.
/// The exponent `r k` is tracked as `q m + rem` (at most one carry per step because `k < m`), the
/// tables are read by indexing (so out-of-range indices panic) and `hi` and `lo` may be the
/// conjugated tables for an inverse transform. Rounds as the scalar `y * (hi * lo)`, bit for bit.
///
/// # Safety
/// The caller must have checked that the CPU has AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn twiddle_row(out: &mut [Complex], y: &[Complex], hi: &[Complex], lo: &[Complex], k: usize, m: usize) {
    assert!(y.len() == out.len() && k < m && lo.len() >= m);
    #[inline]
    #[target_feature(enable = "avx2")]
    fn cmul(a: __m256d, w: __m256d) -> __m256d {
        let (wr, wi) = (_mm256_movedup_pd(w), _mm256_permute_pd::<0b1111>(w));
        let swapped = _mm256_permute_pd::<0b0101>(a);
        // even lanes: re * wr - im * wi, odd lanes: im * wr + re * wi (the scalar order, no fma)
        _mm256_addsub_pd(_mm256_mul_pd(a, wr), _mm256_mul_pd(swapped, wi))
    }
    // SAFETY (all loads and stores): `c` is a reference to a `Complex` (`repr(C)`, two `f64`), so
    // 16 bytes are readable from it; the stores below are at `i` and `i + 1` with `i + 2 <= len`.
    let load2 = |c: &Complex| unsafe { _mm_loadu_pd(c as *const Complex as *const f64) };
    let n = out.len();
    let (mut q, mut rem) = (0usize, 0usize);
    let mut step = || {
        let at = (q, rem);
        rem += k;
        if rem >= m {
            rem -= m;
            q += 1;
        }
        at
    };
    let mut i = 0;
    while i + 2 <= n {
        let ((q0, r0), (q1, r1)) = (step(), step());
        let h = _mm256_set_m128d(load2(&hi[q1]), load2(&hi[q0]));
        let l = _mm256_set_m128d(load2(&lo[r1]), load2(&lo[r0]));
        // SAFETY: `y[i..i + 2]` and `out[i..i + 2]` are in range (`i + 2 <= n`, `y.len() == n`).
        unsafe {
            let a = _mm256_loadu_pd(y.as_ptr().add(i) as *const f64);
            _mm256_storeu_pd(out.as_mut_ptr().add(i) as *mut f64, cmul(a, cmul(h, l)));
        }
        i += 2;
    }
    if i < n {
        let (q0, r0) = step();
        out[i] = y[i] * (hi[q0] * lo[r0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_twiddle_row_equals_the_scalar_product_bit_for_bit() {
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        let (m, r) = (35usize, 36usize);
        let n = m * r;
        let w = |e: usize| Complex::expj(-2.0 * std::f64::consts::PI * e as f64 / n as f64);
        let lo: Vec<Complex> = (0..m).map(w).collect();
        let hi: Vec<Complex> = (0..r).map(|q| w(q * m).scale(0.5)).collect();
        // even and odd lengths, to cover the scalar tail
        for len in [r, r - 1, 1, 2, 3] {
            let y: Vec<Complex> = (0..len).map(|i| Complex::new(i as f64 * 0.3 - 1.0, (i * i) as f64 * 0.01)).collect();
            for k in [0, 1, 7, m - 1] {
                let mut out = vec![Complex::default(); len];
                // SAFETY: AVX2 was checked above.
                unsafe { twiddle_row(&mut out, &y, &hi, &lo, k, m) };
                for (i, (&got, &v)) in out.iter().zip(&y).enumerate() {
                    let e = i * k;
                    let want = v * (hi[e / m] * lo[e % m]);
                    assert!(got.re.to_bits() == want.re.to_bits() && got.im.to_bits() == want.im.to_bits(), "len {len} k {k} i {i}");
                }
            }
        }
    }
}

stages!(plain, "avx2", cmul_plain);
stages!(fused, "avx2,fma", cmul_fused);
// `Isa::Avx512` (D153): the same stages with the AVX-512 subsets of the C++ library's AVX-512 backend
// (C++ D32) enabled, so the compiler may use the EVEX encoding and the 32 vector registers; the
// multiplication is `cmul_plain`, so the bits stay those of the scalar stages.
stages!(evex, "avx2,avx512f,avx512dq,avx512vl", cmul_plain);
