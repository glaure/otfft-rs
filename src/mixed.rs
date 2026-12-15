//! Mixed-radix Stockham stages for lengths `2^a 3^b 5^c 7^d` (README step 6, D44, D52).
//!
//! The same decimation-in-frequency autosort scheme as the power-of-two stages, one stage per
//! radix `r` (8, 4 or 2 for the power of two, then 7, 5, 3): the `r` inputs of a butterfly are `N/r` apart in the
//! stride-`s` layout, a butterfly specific to the radix gives the `r` outputs, and output `t` is
//! multiplied by `exp(-+2 pi i p t / n)` from the plan's twiddle table (read once per `p`, not per
//! value). The butterflies of 3, 5 and 7 use the symmetry of the roots of unity: for `a_j` and
//! `a_(r-j)` the sum and the difference, so a prime radix `r` needs `(r - 1)^2` real multiplications
//! rather than `r^2` complex ones (`4 r^2` real). Scalar code, and AVX2 stages (`avx2::plain::mixed_stage`, D54; the first stage D55)
//! on a CPU with AVX2.

use crate::small::{dft4, dft8, dir, mj};
use crate::{Complex, Isa, scale_if};

/// The radices of a length `n` made only of the factors 2, 3, 5 and 7, largest first (pairs of
/// factors 2 are one radix 4), or `None` if `n` has another prime factor. `n = 1` has none.
pub(crate) fn radices(n: usize) -> Option<Vec<usize>> {
    if n == 0 {
        return None;
    }
    let mut rest = n;
    let mut out = Vec::new();
    // the power-of-two radices first (8, then 4 or 2): the stride of the odd radices is then even,
    // so their AVX2 stages have no scalar tail, and a radix 8 saves a stage (D59)
    let a = n.trailing_zeros() as usize;
    let (eights, rest_bits) = if a % 3 == 1 && a >= 4 { ((a - 4) / 3, 4) } else { (a / 3, a % 3) };
    out.extend(std::iter::repeat_n(8, eights));
    out.extend(std::iter::repeat_n(4, rest_bits / 2));
    if rest_bits % 2 == 1 {
        out.push(2);
    }
    rest >>= a;
    for p in [7, 5, 3] {
        while rest.is_multiple_of(p) {
            out.push(p);
            rest /= p;
        }
    }
    (rest == 1).then_some(out)
}

/// `cos(2 pi k / r)` and `sin(2 pi k / r)` for `k` in `0..=(r - 1) / 2`, for r = 3, 5 and 7.
const COS3: [f64; 2] = [1.0, -0.5];
const SIN3: [f64; 2] = [0.0, 0.866_025_403_784_438_6];
const COS5: [f64; 3] = [1.0, 0.309_016_994_374_947_45, -0.809_016_994_374_947_5];
const SIN5: [f64; 3] = [0.0, 0.951_056_516_295_153_5, 0.587_785_252_292_473_1];
const COS7: [f64; 4] = [1.0, 0.623_489_801_858_733_6, -0.222_520_933_956_314_4, -0.900_968_867_902_419_1];
const SIN7: [f64; 4] = [0.0, 0.781_831_482_468_029_8, 0.974_927_912_181_823_6, 0.433_883_739_117_558_1];

/// `cos(2 pi k / r)` and `sin(2 pi k / r)` for `k` in `1..=(r - 1) / 2` (r = 3, 5, 7), padded with
/// zeros to three entries; for the AVX2 butterflies.
#[cfg(target_arch = "x86_64")]
pub(crate) fn trig(r: usize) -> ([f64; 3], [f64; 3]) {
    match r {
        3 => ([COS3[1], 0.0, 0.0], [SIN3[1], 0.0, 0.0]),
        5 => ([COS5[1], COS5[2], 0.0], [SIN5[1], SIN5[2], 0.0]),
        7 => ([COS7[1], COS7[2], COS7[3]], [SIN7[1], SIN7[2], SIN7[3]]),
        _ => unreachable!("odd prime radices are 3, 5 and 7"),
    }
}

/// The DFT of an odd prime number `R = 2 H + 1` of values: with `s_j = a_j + a_(R-j)` and
/// `d_j = a_j - a_(R-j)`, `X[m] = a_0 + sum over j of cos(2 pi j m / R) s_j - i sin(2 pi j m / R) d_j`
/// and `X[R-m]` has the sign of the sine term reversed.
#[inline(always)]
fn dft_odd<const R: usize, const H: usize, const INV: bool>(a: [Complex; R], cos: [f64; H], sin: [f64; H]) -> [Complex; R] {
    // `cos[k - 1]` and `sin[k - 1]` are `cos` and `sin` of `2 pi k / R` for `k` in `1..=H`
    let mut out = [Complex::default(); R];
    let mut sum = [Complex::default(); H];
    let mut dif = [Complex::default(); H];
    let mut x0 = a[0];
    for j in 0..H {
        sum[j] = a[j + 1] + a[R - 1 - j];
        dif[j] = a[j + 1] - a[R - 1 - j];
        x0 = x0 + sum[j];
    }
    out[0] = x0;
    for m in 1..=H {
        let (mut t, mut u) = (a[0], Complex::default());
        for j in 1..=H {
            let idx = (j * m) % R;
            let (c, sg) = if idx <= H { (cos[idx - 1], sin[idx - 1]) } else { (cos[R - idx - 1], -sin[R - idx - 1]) };
            t = t + sum[j - 1].scale(c);
            u = u + dif[j - 1].scale(sg);
        }
        let u = mj::<INV>(u);
        out[m] = t + u;
        out[R - m] = t - u;
    }
    out
}

#[inline(always)]
pub(crate) fn dft<const R: usize, const INV: bool>(a: [Complex; R]) -> [Complex; R] {
    // one arm per radix; the others are not reached for this `R`
    let mut out = [Complex::default(); R];
    match R {
        2 => {
            out[0] = a[0] + a[1];
            out[1] = a[0] - a[1];
        }
        4 => out.copy_from_slice(&dft4::<INV>([a[0], a[1], a[2], a[3]])),
        8 => out.copy_from_slice(&dft8::<INV>([a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]])),
        3 => out.copy_from_slice(&dft_odd::<3, 1, INV>([a[0], a[1], a[2]], [COS3[1]], [SIN3[1]])),
        5 => out.copy_from_slice(&dft_odd::<5, 2, INV>(
            [a[0], a[1], a[2], a[3], a[4]],
            [COS5[1], COS5[2]],
            [SIN5[1], SIN5[2]],
        )),
        7 => out.copy_from_slice(&dft_odd::<7, 3, INV>(
            [a[0], a[1], a[2], a[3], a[4], a[5], a[6]],
            [COS7[1], COS7[2], COS7[3]],
            [SIN7[1], SIN7[2], SIN7[3]],
        )),
        _ => unreachable!("the radices are 2, 3, 4, 5, 7 and 8"),
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn stage_r<const R: usize, const SCALE: bool, const INV: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    k: f64,
) {
    let m = n / R;
    let step = twiddle.len() / n; // twiddle index of `exp(-2 pi i / n)`
    for p in 0..m {
        let mut w = [Complex::new(1.0, 0.0); R];
        for (t, v) in w.iter_mut().enumerate().skip(1) {
            *v = dir::<INV>(twiddle[t * p * step]);
        }
        for q in 0..s {
            let a: [Complex; R] = std::array::from_fn(|j| src[q + s * (p + j * m)]);
            let y = dft::<R, INV>(a);
            for (t, v) in y.iter().enumerate() {
                let out = if p == 0 || t == 0 { *v } else { *v * w[t] };
                dst[q + s * (R * p + t)] = scale_if::<SCALE>(out, k);
            }
        }
    }
}

/// One stage with the radix `r` (2, 3, 4, 5 or 7): `src` to `dst`, current length `n` (a multiple
/// of `r`), stride `s`, `twiddle` the plan's table (`exp(-2 pi i k / total)`, `total = n * s`). The
/// scale `k` is applied if `SCALE`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    n: usize,
    s: usize,
    r: usize,
    inverse: bool,
    k: f64,
    isa: Isa,
) {
    #[cfg(not(target_arch = "x86_64"))]
    let _ = isa;
    #[cfg(target_arch = "x86_64")]
    if isa == Isa::Avx2 && s == 1 {
        macro_rules! first {
            ($r:literal) => {
                // SAFETY: a plan has `Isa::Avx2` only if the CPU has AVX2 (`Isa::is_available`).
                unsafe { crate::avx2::plain::mixed_first::<$r, SCALE>(src, dst, twiddle, n, inverse, k) }
            };
        }
        match r {
            2 => first!(2),
            3 => first!(3),
            4 => first!(4),
            8 => first!(8),
            5 => first!(5),
            7 => first!(7),
            _ => unreachable!("the radices are 2, 3, 4, 5, 7 and 8"),
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if isa == Isa::Avx2 && s >= 2 {
        macro_rules! wide {
            ($r:literal) => {
                // SAFETY: a plan has `Isa::Avx2` only if the CPU has AVX2 (`Isa::is_available`).
                unsafe { crate::avx2::plain::mixed_stage::<$r, SCALE>(src, dst, twiddle, n, s, inverse, k) }
            };
        }
        match r {
            2 => wide!(2),
            3 => wide!(3),
            4 => wide!(4),
            8 => wide!(8),
            5 => wide!(5),
            7 => wide!(7),
            _ => unreachable!("the radices are 2, 3, 4, 5, 7 and 8"),
        }
        return;
    }
    macro_rules! go {
        ($r:literal) => {
            if inverse {
                stage_r::<$r, SCALE, true>(src, dst, twiddle, n, s, k)
            } else {
                stage_r::<$r, SCALE, false>(src, dst, twiddle, n, s, k)
            }
        };
    }
    match r {
        2 => go!(2),
        3 => go!(3),
        4 => go!(4),
        8 => go!(8),
        5 => go!(5),
        7 => go!(7),
        _ => unreachable!("the radices are 2, 3, 4, 5, 7 and 8"),
    }
}

#[cfg(test)]
mod radix_tests {
    use super::radices;

    /// The power of two goes first in radices 8 (4 or 2 for the rest), the odd primes follow
    /// largest first; a length with another prime factor, and 0, have none.
    #[test]
    fn the_radices_of_a_length() {
        assert_eq!(radices(1), Some(vec![]));
        assert_eq!(radices(6), Some(vec![2, 3]));
        assert_eq!(radices(12), Some(vec![4, 3]));
        assert_eq!(radices(16), Some(vec![4, 4]));
        assert_eq!(radices(480), Some(vec![8, 4, 5, 3]));
        assert_eq!(radices(1000), Some(vec![8, 5, 5, 5]));
        assert_eq!(radices(128 * 7), Some(vec![8, 4, 4, 7]));
        assert_eq!(radices(3 * 3 * 7), Some(vec![7, 3, 3]));
        assert_eq!(radices(11), None);
        assert_eq!(radices(0), None);
        for n in 1..2000usize {
            if let Some(r) = radices(n) {
                assert_eq!(r.iter().product::<usize>(), n, "n = {n}");
            }
        }
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// One stage with `Isa::Avx2` equals the scalar stage bit for bit (the same operations in the
    /// same order, no fused multiply-add), for every radix, odd and even `s`, both directions,
    /// with and without the scale.
    #[test]
    fn the_avx2_stage_equals_the_scalar_stage_bit_for_bit() {
        if !Isa::Avx2.is_available() {
            return;
        }
        for r in [2, 3, 4, 5, 7, 8] {
            for s in [1, 2, 3, 4, 5, 6, 7, 9, 12, 15] {
                for mult in [1, 2, 3, 4, 5, 8] {
                    let n = r * mult;
                    let total = n * s;
                    let twiddle: Vec<Complex> =
                        (0..total).map(|k| Complex::expj(-2.0 * PI * k as f64 / total as f64)).collect();
                    let x: Vec<Complex> = (0..total)
                        .map(|i| Complex::new((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos() - 0.3))
                        .collect();
                    for inverse in [false, true] {
                        let mut a = vec![Complex::default(); total];
                        let mut b = vec![Complex::default(); total];
                        stage::<true>(&x, &mut a, &twiddle, n, s, r, inverse, 0.25, Isa::Scalar);
                        stage::<true>(&x, &mut b, &twiddle, n, s, r, inverse, 0.25, Isa::Avx2);
                        let same = |u: &[Complex], v: &[Complex]| {
                            u.iter().zip(v).all(|(p, q)| p.re.to_bits() == q.re.to_bits() && p.im.to_bits() == q.im.to_bits())
                        };
                        assert!(same(&a, &b), "r = {r}, s = {s}, n = {n}, inverse = {inverse}, scaled");
                        stage::<false>(&x, &mut a, &twiddle, n, s, r, inverse, 1.0, Isa::Scalar);
                        stage::<false>(&x, &mut b, &twiddle, n, s, r, inverse, 1.0, Isa::Avx2);
                        assert!(same(&a, &b), "r = {r}, s = {s}, n = {n}, inverse = {inverse}");
                    }
                }
            }
        }
    }
}
