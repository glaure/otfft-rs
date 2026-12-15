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

impl Bluestein {
    pub(crate) fn new(n: usize) -> Result<Self, Error> {
        let padded = (2 * n - 1).next_power_of_two();
        let inner = ComplexFft::new(padded)?;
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
