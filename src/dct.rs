//! DCT-II and its inverse, in place (README step 5, D43).
//!
//! `fwd0` computes `X[k] = sum over n of x[n] * cos(pi (n + 1/2) k / N)`: half of what FFTW's
//! `REDFT10` computes, and not orthogonalised, as the C++ library (DCT-1). The method is the one of
//! the C++ `DCT0`: the samples are reordered (`y[p] = x[2p]`, `y[N-1-p] = x[2p+1]`), the real FFT
//! of the reordered signal `Y` gives `X[k] = Re(conj(v[k]) Y[k])` with `v[k] = exp(i pi k / (2N))`,
//! and the inverse undoes the steps.

use crate::{Complex, Direction, Error, RealFft, Scale};

/// Plan of a DCT-II of length 1 (the identity) or an even length (D53).
#[derive(Clone, Debug)]
pub struct RealDct {
    n: usize,
    /// The real FFT of length `n`; none for `n = 1`.
    rfft: Option<RealFft>,
    /// `exp(i pi k / (2 n))` for `k` in `0..n`.
    weight: Vec<Complex>,
}

impl RealDct {
    /// Plan for length `n`: 1, or an even length (the real FFT of length `n` inside, D53).
    pub fn new(n: usize) -> Result<Self, Error> {
        if n == 0 || (n > 1 && !n.is_multiple_of(2)) {
            return Err(Error::UnsupportedLength(n));
        }
        let rfft = if n >= 2 { Some(RealFft::new(n)?) } else { None };
        let theta0 = std::f64::consts::PI / (2.0 * n as f64);
        let mut weight = vec![Complex::default(); n];
        for p in 0..=n / 2 {
            let (s, c) = (p as f64 * theta0).sin_cos();
            // `exp(i theta)` for `p` and, by `exp(i (pi/2 - theta))`, for `n - p`: exact mirror values
            weight[p] = Complex::new(c, s);
            if p > 0 {
                weight[n - p] = Complex::new(s, c);
            }
        }
        Ok(RealDct { n, rfft, weight })
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Length of the real work buffer and of the complex work buffer of `process`.
    pub fn scratch_len(&self) -> usize {
        self.n
    }

    /// In-place DCT-II (`Direction::Forward`) or its inverse (`Direction::Inverse`, a DCT-III:
    /// `x[n] = X[0] + 2 sum over k >= 1 of X[k] cos(pi (n + 1/2) k / N)` before scaling) of `x`.
    /// `y` (real) and `z` (complex) are work buffers of `scratch_len()` values. `Scale::Length`
    /// divides by `N`; `Scale::Unitary` divides by `sqrt(N)` and does not orthogonalise (the C++
    /// library has no unitary variant, DCT-4).
    pub fn process(
        &self,
        x: &mut [f64],
        y: &mut [f64],
        z: &mut [Complex],
        dir: Direction,
        scale: Scale,
    ) -> Result<(), Error> {
        for got in [x.len(), y.len(), z.len()] {
            if got != self.n {
                return Err(Error::WrongBufferLength { expected: self.n, got });
            }
        }
        let n = self.n;
        let factor = match scale {
            Scale::None => 1.0,
            Scale::Length => 1.0 / n as f64,
            Scale::Unitary => 1.0 / (n as f64).sqrt(),
        };
        let Some(rfft) = &self.rfft else {
            x[0] *= factor; // N = 1: the DCT is the identity
            return Ok(());
        };
        match dir {
            Direction::Forward => {
                for p in 0..n / 2 {
                    y[p] = x[2 * p];
                    y[n - p - 1] = x[2 * p + 1];
                }
                rfft.process_fwd(y, z, scale)?;
                for ((out, v), zk) in x.iter_mut().zip(&self.weight).zip(z.iter()) {
                    *out = v.re * zk.re + v.im * zk.im;
                }
            }
            Direction::Inverse => {
                z[0] = Complex::new(x[0], 0.0);
                for k in 1..n {
                    z[k] = self.weight[k] * Complex::new(x[k], -x[n - k]);
                }
                rfft.process_inv(z, y, scale)?;
                for p in 0..n / 2 {
                    x[2 * p] = y[p];
                    x[2 * p + 1] = y[n - p - 1];
                }
            }
        }
        Ok(())
    }

    fn run_alloc(&self, x: &mut [f64], dir: Direction, scale: Scale) {
        let mut y = vec![0.0; self.n];
        let mut z = vec![Complex::default(); self.n];
        self.process(x, &mut y, &mut z, dir, scale).expect("buffer of the length of the plan");
    }

    // The names of the C++ library. The `_alloc` versions allocate the work buffers on each
    // call; use `process` to reuse them. They panic if `x` has the wrong length.

    /// Forward, scaled by 1/N (like `OTFFT::RealDCT::fwd`).
    pub fn fwd_alloc(&self, x: &mut [f64]) {
        self.run_alloc(x, Direction::Forward, Scale::Length);
    }
    /// Forward, no scale.
    pub fn fwd0_alloc(&self, x: &mut [f64]) {
        self.run_alloc(x, Direction::Forward, Scale::None);
    }
    /// Forward, scaled by 1/N (the same as `fwd_alloc`, as in the C++ library).
    pub fn fwdn_alloc(&self, x: &mut [f64]) {
        self.fwd_alloc(x);
    }
    /// Inverse, no scale (so `inv(fwd(x)) == x`).
    pub fn inv_alloc(&self, x: &mut [f64]) {
        self.run_alloc(x, Direction::Inverse, Scale::None);
    }
    /// Inverse, no scale (the same as `inv_alloc`, as in the C++ library).
    pub fn inv0_alloc(&self, x: &mut [f64]) {
        self.inv_alloc(x);
    }
    /// Inverse, scaled by 1/N.
    pub fn invn_alloc(&self, x: &mut [f64]) {
        self.run_alloc(x, Direction::Inverse, Scale::Length);
    }
}
