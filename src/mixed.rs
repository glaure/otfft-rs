//! Mixed-radix Stockham stages for lengths `2^a 3^b 5^c 7^d` (README step 6, D44).
//!
//! The same decimation-in-frequency autosort scheme as the power-of-two stages, with one generic
//! stage for any radix `r` (4, 2, 3, 5 or 7 here): the `r` inputs of a butterfly are `N/r` apart in
//! the stride-`s` layout, an `r`-point DFT with the `r`-th roots of unity gives the outputs, and
//! output `t` is multiplied by `exp(-+2 pi i p t / n)` from the plan's twiddle table. Scalar code;
//! the radix-specific butterflies and SIMD stages are not done (see D44).

use crate::{Complex, scale_if};

/// The radices of a length `n` made only of the factors 2, 3, 5 and 7, largest first (pairs of
/// factors 2 are one radix 4), or `None` if `n` has another prime factor. `n = 1` has none.
pub(crate) fn radices(n: usize) -> Option<Vec<usize>> {
    let mut rest = n;
    let mut out = Vec::new();
    for p in [7, 5, 3] {
        while rest.is_multiple_of(p) {
            out.push(p);
            rest /= p;
        }
    }
    while rest.is_multiple_of(4) {
        out.push(4);
        rest /= 4;
    }
    if rest == 2 {
        out.push(2);
        rest = 1;
    }
    (n >= 1 && rest == 1).then_some(out)
}

/// The `r`-th roots of unity `exp(-2 pi i k / r)` for `k` in `0..r`.
pub(crate) fn roots(r: usize) -> Vec<Complex> {
    (0..r).map(|k| Complex::expj(-2.0 * std::f64::consts::PI * k as f64 / r as f64)).collect()
}

/// One stage with the radix `r`: `src` to `dst`, current length `n` (a multiple of `r`), stride `s`,
/// `total = n * s` the length of the plan, `twiddle` its table (`exp(-2 pi i k / total)`), `roots`
/// the `r`-th roots of unity. The scale `k` is applied if `SCALE`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage<const SCALE: bool>(
    src: &[Complex],
    dst: &mut [Complex],
    twiddle: &[Complex],
    roots: &[Complex],
    n: usize,
    s: usize,
    r: usize,
    inverse: bool,
    k: f64,
) {
    let m = n / r;
    let step = twiddle.len() / n; // twiddle index of `exp(-2 pi i / n)`
    let conj = |w: Complex| if inverse { w.conj() } else { w };
    let mut a = [Complex::default(); 7];
    for p in 0..m {
        for q in 0..s {
            for (j, v) in a.iter_mut().enumerate().take(r) {
                *v = src[q + s * (p + j * m)];
            }
            for t in 0..r {
                // `sum over j of a[j] * root^(j t)`, then the twiddle factor `w_n^(p t)`
                let mut sum = a[0];
                for (j, v) in a.iter().enumerate().take(r).skip(1) {
                    sum = sum + *v * conj(roots[(j * t) % r]);
                }
                let out = if t == 0 { sum } else { sum * conj(twiddle[t * p * step]) };
                dst[q + s * (r * p + t)] = scale_if::<SCALE>(out, k);
            }
        }
    }
}
