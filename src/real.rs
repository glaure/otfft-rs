//! Real FFT (README step 5, D41): the spectrum of `N` real values, and back.
//!
//! A real transform of length `N` runs a complex transform of length `M = N / 2` on the pairs
//! `z[n] = x[2n] + i x[2n+1]` and splits the result into the spectrum of the even and of the odd
//! samples: `X[k] = Xe[k] + w^k Xo[k]` with `w = exp(-2 pi i / N)`, where
//! `Xe[k] = (Z[k] + conj(Z[M-k])) / 2` and `Xo[k] = (Z[k] - conj(Z[M-k])) / (2 i)`. The inverse
//! undoes the split. Both write all `N` bins, as the C++ library does (`RFFT-1`).

use crate::{Complex, ComplexFft, Direction, Error, Scale};

/// Plan of a real FFT of a power-of-two length, at least 2.
#[derive(Clone, Debug)]
pub struct RealFft {
    n: usize,
    /// The complex transform of length `n / 2`.
    half: ComplexFft,
    /// `exp(-2 pi i k / n)` for `k` in `0..=n/2`.
    twiddle: Vec<Complex>,
}

impl RealFft {
    /// Plan for length `n`, a power of two and at least 2 (so even).
    pub fn new(n: usize) -> Result<Self, Error> {
        if n < 2 || !n.is_power_of_two() {
            return Err(Error::UnsupportedLength(n));
        }
        let m = n / 2;
        let half = ComplexFft::new(m)?;
        let mut twiddle: Vec<Complex> =
            (0..=m).map(|k| Complex::expj(-2.0 * std::f64::consts::PI * k as f64 / n as f64)).collect();
        twiddle[m] = Complex::new(-1.0, 0.0); // exp(-i pi), exactly
        Ok(RealFft { n, half, twiddle })
    }

    /// Number of real values, and of spectrum bins.
    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    fn factor(&self, scale: Scale) -> f64 {
        match scale {
            Scale::None => 1.0,
            Scale::Length => 1.0 / self.n as f64,
            Scale::Unitary => 1.0 / (self.n as f64).sqrt(),
        }
    }

    /// Forward transform: reads the `n` real values `x` and writes the whole spectrum, `n` bins
    /// (the upper half is the conjugate mirror of the lower one), into `y`. `x` is not changed.
    pub fn process_fwd(&self, x: &[f64], y: &mut [Complex], scale: Scale) -> Result<(), Error> {
        if x.len() != self.n {
            return Err(Error::WrongBufferLength { expected: self.n, got: x.len() });
        }
        if y.len() != self.n {
            return Err(Error::WrongBufferLength { expected: self.n, got: y.len() });
        }
        let m = self.n / 2;
        let f = self.factor(scale);
        for (z, pair) in y.iter_mut().zip(x.as_chunks::<2>().0) {
            *z = Complex::new(pair[0], pair[1]);
        }
        // the upper half of `y` is the scratch buffer of the complex transform
        let (lo, hi) = y.split_at_mut(m);
        self.half.process(lo, hi, Direction::Forward, Scale::None)?;
        // `X[k] = (a + conj b) / 2 + w * (a - conj b) * (-i / 2)`, `a = Z[k]`, `b = Z[M-k]`
        let bin = |a: Complex, b: Complex, w: Complex| {
            let (s, d) = (a + b.conj(), a - b.conj());
            let t = w * Complex::new(d.im, -d.re); // (a - conj b) * (-i)
            Complex::new(0.5 * (s.re + t.re), 0.5 * (s.im + t.im)).scale(f)
        };
        for k in 0..=m / 2 {
            let (p, q) = (y[k], y[(m - k) % m]);
            let xk = bin(p, q, self.twiddle[k]);
            // `w^(M-k) = -conj(w^k)`, which is the table entry `M - k`
            let xmk = bin(q, p, self.twiddle[m - k]);
            y[k] = xk;
            y[m - k] = xmk;
            if k > 0 {
                y[self.n - k] = xk.conj();
                y[m + k] = xmk.conj();
            }
        }
        Ok(())
    }

    /// Inverse transform: reads the whole spectrum `x` (`n` bins) and writes the `n` real values
    /// into `y`. **`x` is destroyed.**
    pub fn process_inv(&self, x: &mut [Complex], y: &mut [f64], scale: Scale) -> Result<(), Error> {
        if x.len() != self.n {
            return Err(Error::WrongBufferLength { expected: self.n, got: x.len() });
        }
        if y.len() != self.n {
            return Err(Error::WrongBufferLength { expected: self.n, got: y.len() });
        }
        let m = self.n / 2;
        let f = self.factor(scale);
        // `Z[k] = (X[k] + X[k+M]) + i (X[k] - X[k+M]) conj(w^k)`, the input of the inverse
        // complex transform of length M, which gives `x[2n] + i x[2n+1]`
        for k in 0..m {
            let (a, b) = (x[k], x[k + m]);
            let (s, d) = (a + b, (a - b) * self.twiddle[k].conj());
            x[k] = Complex::new(s.re - d.im, s.im + d.re).scale(f);
        }
        let (lo, hi) = x.split_at_mut(m);
        self.half.process(lo, hi, Direction::Inverse, Scale::None)?;
        for (pair, z) in y.as_chunks_mut::<2>().0.iter_mut().zip(lo.iter()) {
            pair[0] = z.re;
            pair[1] = z.im;
        }
        Ok(())
    }

    fn checked<T>(r: Result<T, Error>) -> T {
        r.expect("buffer of the length of the plan")
    }

    /// Forward, scaled by 1/N (like `OTFFT::RealFFT::fwd`). Panics if a buffer has the wrong length.
    pub fn fwd(&self, x: &[f64], y: &mut [Complex]) {
        Self::checked(self.process_fwd(x, y, Scale::Length));
    }
    /// Forward, no scale.
    pub fn fwd0(&self, x: &[f64], y: &mut [Complex]) {
        Self::checked(self.process_fwd(x, y, Scale::None));
    }
    /// Forward, scaled by 1/sqrt(N).
    pub fn fwdu(&self, x: &[f64], y: &mut [Complex]) {
        Self::checked(self.process_fwd(x, y, Scale::Unitary));
    }
    /// Inverse, no scale (so `inv(fwd(x)) == x`). `x` is destroyed.
    pub fn inv(&self, x: &mut [Complex], y: &mut [f64]) {
        Self::checked(self.process_inv(x, y, Scale::None));
    }
    /// Inverse, scaled by 1/sqrt(N). `x` is destroyed.
    pub fn invu(&self, x: &mut [Complex], y: &mut [f64]) {
        Self::checked(self.process_inv(x, y, Scale::Unitary));
    }
    /// Inverse, scaled by 1/N. `x` is destroyed.
    pub fn invn(&self, x: &mut [Complex], y: &mut [f64]) {
        Self::checked(self.process_inv(x, y, Scale::Length));
    }
}
