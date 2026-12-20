//! Bluestein's algorithm: a DFT of any length `N` through power-of-two FFTs (README step 6, D45).
//!
//! With the chirp `c[n] = exp(-i pi n^2 / N)` and `n k = (n^2 + k^2 - (k - n)^2) / 2`:
//! `X[k] = c[k] * sum over n of (x[n] c[n]) * conj(c[k - n])`, a convolution of length `2N - 1` that
//! is done with FFTs of a power-of-two length `L >= 2N - 1`. The spectrum of the kernel
//! `conj(c)`, divided by `L`, is made once when the plan is made (as the C++ library does, its D41).
//! The inverse transform is the conjugate of the forward transform of the conjugated input.

use crate::{Complex, ComplexFft, Direction, Error, Scale};

/// The data of a Bluestein plan of length `n`.
#[derive(Clone, Debug)]
pub(crate) struct Bluestein {
    n: usize,
    /// The FFT of the padded length `L`, a power of two.
    inner: ComplexFft,
    /// `exp(-i pi k^2 / n)` for `k` in `0..n`.
    chirp: Vec<Complex>,
    /// The FFT of the wrapped kernel `conj(chirp)`, divided by `L`; `L` values.
    kernel: Vec<Complex>,
}

/// The length `L >= 2 n - 1` of the convolution: a power of two, or a length with the prime factors
/// 2, 3, 5 and 7 (mixed radix, D44) where its estimated time is smaller (D64). The estimate is `L`
/// times a factor for the plan: 1 for a power of two, 1.15 for a mixed-radix plan, and 1.2 more where
/// the power of two in `L` is below 8 (the first stage is then radix 2 or 4: more passes) or above
/// 1024 (the strides of the stages map to few cache sets, as in D62).
pub(crate) fn padded_len(n: usize) -> usize {
    let min = 2 * n - 1;
    let pow2 = min.next_power_of_two();
    let mut best = (pow2 as f64, pow2);
    // a mixed length above `pow2 / 1.15` cannot win
    for l in min..(pow2 as f64 / 1.15) as usize {
        let v2 = l.trailing_zeros();
        let penalty = if !(3..=10).contains(&v2) { 1.15 * 1.2 } else { 1.15 };
        let cost = l as f64 * penalty;
        if cost < best.0 && crate::mixed::radices(l).is_some() {
            best = (cost, l);
        }
    }
    best.1
}

impl Bluestein {
    pub(crate) fn new(n: usize) -> Result<Self, Error> {
        let padded = padded_len(n);
        let inner = ComplexFft::new_inner(padded)?;
        // `k^2 mod 2n` keeps the angle small and exact; `k^2` is a `u64`, so no overflow below
        // 2^32 values (the C++ issue #16 was an `int` overflow in such an index product)
        let chirp: Vec<Complex> = (0..n as u64)
            .map(|k| {
                let r = (k * k) % (2 * n as u64);
                Complex::expj(-std::f64::consts::PI * r as f64 / n as f64)
            })
            .collect();
        let mut kernel = vec![Complex::default(); padded];
        kernel[0] = chirp[0].conj();
        for k in 1..n {
            kernel[k] = chirp[k].conj();
            kernel[padded - k] = chirp[k].conj();
        }
        let mut scratch = vec![Complex::default(); padded];
        inner.process(&mut kernel, &mut scratch, Direction::Forward, Scale::Length)?;
        Ok(Bluestein { n, inner, chirp, kernel })
    }

    /// The instruction set of the power-of-two FFT inside.
    pub(crate) fn isa(&self) -> crate::Isa {
        self.inner.isa()
    }

    /// Length of the scratch buffer: the padded length for the convolution, and the same again for
    /// the scratch buffer of the FFT.
    pub(crate) fn scratch_len(&self) -> usize {
        2 * self.inner.len()
    }

    /// Transform of `x` (`n` values) with `scratch` of `scratch_len()` values; the result is
    /// multiplied by `factor` if there is one.
    pub(crate) fn run(&self, x: &mut [Complex], scratch: &mut [Complex], inverse: bool, factor: Option<f64>) {
        let (n, padded) = (self.n, self.inner.len());
        let (a, rest) = scratch.split_at_mut(padded);
        if inverse {
            for v in x.iter_mut() {
                *v = v.conj();
            }
        }
        for ((out, v), c) in a.iter_mut().zip(x.iter()).zip(&self.chirp) {
            *out = *v * *c;
        }
        a[n..].fill(Complex::default());
        let run = |a: &mut [Complex], rest: &mut [Complex], dir| {
            self.inner.process(a, rest, dir, Scale::None).expect("buffers of the padded length");
        };
        run(a, rest, Direction::Forward);
        for (v, k) in a.iter_mut().zip(&self.kernel) {
            *v = *v * *k;
        }
        run(a, rest, Direction::Inverse);
        let f = factor.unwrap_or(1.0);
        for ((out, v), c) in x.iter_mut().zip(a.iter()).zip(&self.chirp) {
            let y = *v * *c;
            let y = if inverse { y.conj() } else { y };
            *out = if factor.is_some() { y.scale(f) } else { y };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::padded_len;

    #[test]
    fn the_padded_length_is_a_power_of_two_or_a_smooth_length_with_a_smaller_estimate() {
        for n in 2..3000usize {
            let l = padded_len(n);
            assert!(l >= 2 * n - 1, "n {n}");
            let pow2 = (2 * n - 1).next_power_of_two();
            assert!(l == pow2 || (l < pow2 && crate::mixed::radices(l).is_some()), "n {n}: {l}");
            if l != pow2 {
                // a mixed length is chosen only well below the power of two
                assert!((l as f64) * 1.15 < pow2 as f64, "n {n}: {l} against {pow2}");
            }
        }
        // where the power of two is tight it stays
        assert_eq!(padded_len(1009), 2048);
        // where it is far above, the measured best candidates (B50): 7 smooth, not 2^12 * 49 and not 3 * 2^k
        assert_eq!(padded_len(140009), 282_240);
        assert_eq!(padded_len(100003), 201_600);
    }
}
