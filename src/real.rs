//! Real FFT (README step 5, D41): the spectrum of `N` real values, and back.
//!
//! A real transform of length `N` runs a complex transform of length `M = N / 2` on the pairs
//! `z[n] = x[2n] + i x[2n+1]` and splits the result into the spectrum of the even and of the odd
//! samples: `X[k] = Xe[k] + w^k Xo[k]` with `w = exp(-2 pi i / N)`, where
//! `Xe[k] = (Z[k] + conj(Z[M-k])) / 2` and `Xo[k] = (Z[k] - conj(Z[M-k])) / (2 i)`. The inverse
//! undoes the split. Both write all `N` bins, as the C++ library does (`RFFT-1`).

use crate::{Complex, ComplexFft, Direction, Error, Isa, Kernel, Scale};

/// Up to this length the forward split is one scalar loop: the call of the AVX2 pairs and the second
/// scalar call cost more than they save (D49).
const SPLIT_SCALAR_MAX: usize = 32;

/// Plan of a real FFT of an even length, at least 2 (D53).
#[derive(Clone, Debug)]
pub struct RealFft {
    n: usize,
    /// The complex transform of length `n / 2`.
    half: ComplexFft,
    /// `exp(-2 pi i k / n)` for `k` in `0..=n/2`.
    twiddle: Vec<Complex>,
}

impl RealFft {
    /// Plan for an even length `n` of at least 2: the complex transform of length `n / 2` is
    /// `ComplexFft::new(n / 2)`, so any even `n` works (mixed radix or Bluestein inside, D53).
    pub fn new(n: usize) -> Result<Self, Error> {
        if n < 2 || !n.is_multiple_of(2) {
            return Err(Error::UnsupportedLength(n));
        }
        Self::from_half(n, ComplexFft::new(n / 2)?)
    }

    /// Plan with the class and the instruction set of the complex transform of length `n / 2`
    /// (`IsaUnavailable` if this CPU lacks it). The split step uses the instruction set as well
    /// (D42): AVX2 for `Avx2` and `Avx2Fma`, scalar code for the others.
    pub fn with_kernel_isa(n: usize, kernel: Kernel, isa: Isa) -> Result<Self, Error> {
        if n < 2 || !n.is_power_of_two() {
            return Err(Error::UnsupportedLength(n));
        }
        Self::from_half(n, ComplexFft::with_kernel_isa(n / 2, kernel, isa)?)
    }

    fn from_half(n: usize, half: ComplexFft) -> Result<Self, Error> {
        let m = n / 2;
        let mut twiddle: Vec<Complex> =
            (0..=m).map(|k| Complex::expj(-2.0 * std::f64::consts::PI * k as f64 / n as f64)).collect();
        twiddle[m] = Complex::new(-1.0, 0.0); // exp(-i pi), exactly
        Ok(RealFft { n, half, twiddle })
    }

    /// The forward complex transform of length `n / 2` of the pairs of `x` (`re`, `im`), to `lo`,
    /// with `hi` as scratch buffer (or an allocated one, as in `half_transform`).
    fn half_transform_from(&self, x: &[f64], lo: &mut [Complex], hi: &mut [Complex]) -> Result<(), Error> {
        debug_assert_eq!(x.len(), 2 * lo.len());
        // SAFETY: `Complex` is `repr(C)` with two `f64` fields, so it has the size of two `f64` and
        // the alignment of one; `x` has `2 * lo.len()` values, which are `lo.len()` complex values,
        // and the shared view lives only for this call while `x` is borrowed.
        let pairs = unsafe { std::slice::from_raw_parts(x.as_ptr().cast::<Complex>(), x.len() / 2) };
        if self.half.scratch_len() == hi.len() {
            self.half.process_from(pairs, lo, hi, Direction::Forward, Scale::None)
        } else {
            let mut scratch = vec![Complex::default(); self.half.scratch_len()];
            self.half.process_from(pairs, lo, &mut scratch, Direction::Forward, Scale::None)
        }
    }

    /// The complex transform of length `n / 2` on `lo`, with `hi` (`n / 2` values) as its scratch
    /// buffer; a Bluestein plan (D45) needs more, and gets a buffer allocated for the call (D53).
    fn half_transform(&self, lo: &mut [Complex], hi: &mut [Complex], dir: Direction) -> Result<(), Error> {
        if self.half.scratch_len() == hi.len() {
            self.half.process(lo, hi, dir, Scale::None)
        } else {
            let mut scratch = vec![Complex::default(); self.half.scratch_len()];
            self.half.process(lo, &mut scratch, dir, Scale::None)
        }
    }

    /// The same plan with the complex transform of length `n / 2` on `threads` threads, where that
    /// is faster: `ComplexFft::with_threads` on the half plan (CFFT-16, RFFT-14), so from
    /// `n = 2 * ComplexFft::THREADS_MIN_LEN` for two or more threads. The split step stays on the
    /// calling thread. Other lengths, and `threads = 0`, stay on the plain plan.
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.half = self.half.with_threads(threads);
        self
    }

    /// `with_threads` whatever the length: `ComplexFft::with_threads_from` on the half plan, which
    /// gets a two-phase transform from the half length `min_len` (a power of two of at least 4).
    pub fn with_threads_from(mut self, threads: usize, min_len: usize) -> Self {
        self.half = self.half.with_threads_from(threads, min_len);
        self
    }

    /// The number of threads a call uses: 1 unless `with_threads` made a two-phase half plan.
    pub fn threads(&self) -> usize {
        self.half.threads()
    }

    /// Whether the complex transform inside is a two-phase transform (on one or more threads).
    pub fn is_two_phase(&self) -> bool {
        self.half.is_two_phase()
    }

    /// The instruction set of this plan.
    pub fn isa(&self) -> Isa {
        self.half.isa()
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
        // The pairs of `x` are the values of the complex transform of length `m`: the first stage
        // reads them from `x`, no copy pass (D56). The upper half of `y` is the scratch buffer.
        let (lo, hi) = y.split_at_mut(m);
        self.half_transform_from(x, lo, hi)?;
        // pairs of bins at once with AVX2, the scalar loop for the rest
        if self.n <= SPLIT_SCALAR_MAX {
            self.split_fwd_scalar(y, 0..m / 2 + 1, f);
            return Ok(());
        }
        self.split_fwd_scalar(y, 0..1, f);
        #[cfg(target_arch = "x86_64")]
        let k = match self.half.isa() {
            // SAFETY: a plan has these instruction sets only if the CPU has their features.
            Isa::Avx2 => unsafe { crate::avx2::plain::real_split_fwd_pairs(y, &self.twiddle, f) },
            Isa::Avx2Fma => unsafe { crate::avx2::fused::real_split_fwd_pairs(y, &self.twiddle, f) },
            _ => 1,
        };
        #[cfg(not(target_arch = "x86_64"))]
        let k = 1;
        self.split_fwd_scalar(y, k..m / 2 + 1, f);
        Ok(())
    }

    /// The split step of the forward transform for the bins `k` of `ks` and their mirrors, one at
    /// a time. `X[k] = (a + conj b) / 2 + w * (a - conj b) * (-i / 2)`, `a = Z[k]`, `b = Z[M-k]`.
    fn split_fwd_scalar(&self, y: &mut [Complex], ks: std::ops::Range<usize>, f: f64) {
        let m = self.n / 2;
        let bin = |a: Complex, b: Complex, w: Complex| {
            let (s, d) = (a + b.conj(), a - b.conj());
            let t = w * Complex::new(d.im, -d.re); // (a - conj b) * (-i)
            Complex::new(0.5 * (s.re + t.re), 0.5 * (s.im + t.im)).scale(f)
        };
        for k in ks {
            let (p, q) = (y[k], y[if k == 0 { 0 } else { m - k }]);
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
        // pairs of bins at once with AVX2 (`m` is even from n = 4), the scalar loop for the rest
        #[cfg(target_arch = "x86_64")]
        let done = match self.half.isa() {
            // SAFETY: a plan has these instruction sets only if the CPU has their features.
            Isa::Avx2 if m.is_multiple_of(2) => {
                unsafe { crate::avx2::plain::real_split_inv(x, &self.twiddle, f) };
                m
            }
            Isa::Avx2Fma if m.is_multiple_of(2) => {
                unsafe { crate::avx2::fused::real_split_inv(x, &self.twiddle, f) };
                m
            }
            _ => 0,
        };
        #[cfg(not(target_arch = "x86_64"))]
        let done = 0;
        for k in done..m {
            let (a, b) = (x[k], x[k + m]);
            let (s, d) = (a + b, (a - b) * self.twiddle[k].conj());
            x[k] = Complex::new(s.re - d.im, s.im + d.re).scale(f);
        }
        let (lo, hi) = x.split_at_mut(m);
        self.half_transform(lo, hi, Direction::Inverse)?;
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
