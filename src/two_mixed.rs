//! Two-phase transform for a length that is not a power of two (D60), after the C++ `TwoPhaseMixed`
//! class (its D40 and D61).
//!
//! `N = R M` with `M` the largest divisor of `N` up to `sqrt(N)`, input `x[R m + r]`. Phase 1 takes
//! a strip of `C` neighbouring `r`, gathers the `C` sequences `x[R m + r]` (over `m`) into the rows
//! of a tile, transforms every row with the plan of length `M` and stores it into `y[k R + r]`.
//! Phase 2 takes a strip of `C` neighbouring `k < M`, multiplies `y[k R + r]` by `W_N^(r k)` (and the
//! scale) while it gathers the rows of the tile, transforms every row with the plan of length `R`
//! and stores `X[k + q M]` into `x`. As in `threads.rs`, `r k = q' M + rem`, so the twiddle is the
//! product of two entries of small tables. Each phase reads and writes the data once, and the tile
//! (`C` rows) stays in the cache, where the stages of the plain plan stream through all `N` values.
//! One thread; the code is safe.

use crate::{Complex, ComplexFft, Direction, Scale};
use std::f64::consts::PI;

/// Strip width: neighbouring values in a piece of a strided row (the value of the C++ library).
const STRIP: usize = 4;

/// Shortest length, and shortest `M`, for which the split is used at all (as in the C++ library).
const MIN_LEN: usize = 1024;
const MIN_M: usize = 32;

#[derive(Clone, Debug)]
pub(crate) struct TwoPhaseMixed {
    m: usize,
    r: usize,
    plan_m: ComplexFft,
    plan_r: ComplexFft,
    /// `W_N^i` for `i < m` and `W_N^(q m)` for `q < r`.
    lo: Vec<Complex>,
    hi: Vec<Complex>,
    /// `lo` conjugated, for the inverse transform
    lo_inv: Vec<Complex>,
    /// AVX2 was detected (`Isa::detect()` is `Avx2` or `Avx512`): the row of twiddle products is computed by `avx2::twiddle_row`
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
    avx2: bool,
}

/// The split `(M, R)` of `n`: `M` the largest divisor up to `sqrt(n)` that is at least 32, with
/// `R <= 16 M` (a longer `R` makes the tile of phase 2 larger than the cache is worth), and neither
/// `M` nor `R` a multiple of 256 (D62). `None` where there is none: the split does not pay.
pub(crate) fn split(n: usize) -> Option<(usize, usize)> {
    if n < MIN_LEN {
        return None;
    }
    let mut m = (n as f64).sqrt() as usize + 1;
    while m * m > n {
        m -= 1;
    }
    while m >= MIN_M {
        let r = n / m;
        if n.is_multiple_of(m) && r <= 16 * m {
            // a row of a multiple of 256 values is a stride of a multiple of 4 KiB: the strips of the
            // phases then map to few sets of the L1 cache (D62)
            if !m.is_multiple_of(256) && !r.is_multiple_of(256) {
                return Some((m, r));
            }
        }
        m -= 1;
    }
    None
}

impl TwoPhaseMixed {
    /// `None` where `n` does not split, or a factor is not 7-smooth (it would be Bluestein, and
    /// `n` is, so this only guards a call with another `n`).
    pub(crate) fn new(n: usize) -> Option<Self> {
        let (m, r) = split(n)?;
        let table = |count: usize, step: usize| -> Vec<Complex> {
            (0..count).map(|j| Complex::expj(-2.0 * PI * (j * step) as f64 / n as f64)).collect()
        };
        let lo = table(m, 1);
        let lo_inv = lo.iter().map(|w| w.conj()).collect();
        let avx2 = cfg!(target_arch = "x86_64") && crate::Isa::detect().has_plain_avx2();
        Some(TwoPhaseMixed { m, r, plan_m: ComplexFft::new_inner(m).ok()?, plan_r: ComplexFft::new_inner(r).ok()?, lo, hi: table(r, m), lo_inv, avx2 })
    }

    /// Transform of `x` with `y` as work space (both `n` values); `factor` is the scale. With `src`
    /// the input is read from it and `x` is only written.
    pub(crate) fn run(&self, src: Option<&[Complex]>, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>) {
        let (m, r, c) = (self.m, self.r, STRIP);
        let dir = if inverse { Direction::Inverse } else { Direction::Forward };
        // the tables of the direction: conjugated for the inverse, `hi` with the scale
        let hi: Vec<Complex> = self.hi.iter().map(|w| w.scale(factor.unwrap_or(1.0))).map(|w| if inverse { w.conj() } else { w }).collect();
        let lo = if inverse { &self.lo_inv } else { &self.lo };
        let mut tile = vec![Complex::default(); c * m.max(r)];
        let mut work = vec![Complex::default(); m.max(r)];

        // Phase 1: `y[k r_total + r]` gets the transform of length `m` of `input[r_total m + r]`.
        let input = src.unwrap_or(&*x);
        for r0 in (0..r).step_by(c) {
            let w = c.min(r - r0);
            // `w` neighbouring values of `input` are contiguous: read them together
            for mi in 0..m {
                for (b, v) in input[r * mi + r0..r * mi + r0 + w].iter().enumerate() {
                    tile[b * m + mi] = *v;
                }
            }
            for row in tile.chunks_exact_mut(m).take(w) {
                self.plan_m.process(row, &mut work[..m], dir, Scale::None).expect("lengths match");
            }
            for (b, row) in tile.chunks_exact(m).take(w).enumerate() {
                for (k, v) in row.iter().enumerate() {
                    y[k * r + r0 + b] = *v;
                }
            }
        }

        // Phase 2: `x[k + q m]` gets the transform of length `r` of `W_N^(r k) y[k r_total + r]`.
        for k0 in (0..m).step_by(c) {
            let w = c.min(m - k0);
            for (b, row) in tile.chunks_exact_mut(r).take(w).enumerate() {
                let k = k0 + b;
                let y_row = &y[k * r..(k + 1) * r];
                #[cfg(target_arch = "x86_64")]
                if self.avx2 {
                    // SAFETY: `self.avx2` is set only when `Isa::detect()` is `Avx2` or `Avx512`, both of which need AVX2.
                    unsafe { crate::avx2::twiddle_row(row, y_row, &hi, lo, k, m) };
                    continue;
                }
                let (mut q, mut rem) = (0, 0);
                for (v, y) in row.iter_mut().zip(y_row) {
                    *v = *y * (hi[q] * lo[rem]);
                    // the exponent grows by `k < m` per step: at most one carry
                    rem += k;
                    if rem >= m {
                        rem -= m;
                        q += 1;
                    }
                }
            }
            for row in tile.chunks_exact_mut(r).take(w) {
                self.plan_r.process(row, &mut work[..r], dir, Scale::None).expect("lengths match");
            }
            for (b, row) in tile.chunks_exact(r).take(w).enumerate() {
                for (q, v) in row.iter().enumerate() {
                    x[k0 + b + q * m] = *v;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn the_split_is_the_largest_divisor_up_to_the_root_without_a_stride_of_4_kib() {
        assert_eq!(split(1_000_000), Some((1000, 1000)));
        assert_eq!(split(1260), Some((35, 36)));
        // 2500 x 2560 and 2560 x 2500 are 4 KiB strides: the next divisor is taken
        assert_eq!(split(6_400_000), Some((2000, 3200)));
        // every divisor pair of 3 * 2^20 has a multiple of 256; below the limits there is none either
        assert_eq!(split(3 << 20), None);
        assert_eq!(split(1000), None);
        for n in (1024..200_000).filter(|n| n % 2 == 0 || n % 3 == 0) {
            if let Some((m, r)) = split(n) {
                assert!(m * r == n && m >= 32 && m * m <= n && r <= 16 * m && !m.is_multiple_of(256) && !r.is_multiple_of(256), "n {n}");
            }
        }
    }
}
