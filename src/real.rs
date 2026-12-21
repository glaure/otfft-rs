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

/// A pointer to the spectrum that the forward split shares between its threads (D106). Each thread
/// touches only the indices of its own bins; see `RealFft::split_fwd_piece`.
#[derive(Clone, Copy)]
struct Shared(*mut Complex);

// SAFETY: the pointer is only used inside `process_fwd`, while the slice it comes from is borrowed
// mutably, by threads that join before it returns and that touch disjoint indices.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

/// Plan of a real FFT of an even length, at least 2 (D53).
#[derive(Clone, Debug)]
pub struct RealFft {
    n: usize,
    /// The complex transform of length `n / 2`.
    half: ComplexFft,
    /// `exp(-2 pi i k / n)` for `k` in `0..=n/2`.
    twiddle: Vec<Complex>,
    /// The factors of the forward split (D122): `u[k] = (1 + i w^k) / 2`, `w^k` the entry `k` of
    /// `twiddle`, for `k` in `0..=n/4`.
    u: Vec<Complex>,
}

/// The `2 * z.len()` values of `z`, real and imaginary parts in turn (D121).
fn values(z: &[Complex]) -> &[f64] {
    // SAFETY: `Complex` is `repr(C)` with two `f64` fields, so `z` is `2 * z.len()` `f64` in a row,
    // aligned for `f64`; the view borrows `z`, so it lives no longer than it.
    unsafe { std::slice::from_raw_parts(z.as_ptr().cast::<f64>(), 2 * z.len()) }
}

impl RealFft {
    /// Plan for an even length `n` of at least 2: the complex transform of length `n / 2` is planned as
    /// `ComplexFft::new(n / 2)` does, with the class of `Kernel::default_for_isa` (D145: `Dif4` at 2^15, whose
    /// work space here lies on the data's 4 KB grid), so any even `n` works (mixed radix or Bluestein inside, D53).
    pub fn new(n: usize) -> Result<Self, Error> {
        if n < 2 || !n.is_multiple_of(2) {
            return Err(Error::UnsupportedLength(n));
        }
        Self::from_half(n, ComplexFft::new_inner(n / 2)?)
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
        // (1 + i w) / 2 = ((1 - w.im) / 2, w.re / 2)
        let u = twiddle[..=m / 2].iter().map(|w| Complex::new(0.5 * (1.0 - w.im), 0.5 * w.re)).collect();
        Ok(RealFft { n, half, twiddle, u })
    }

    /// The forward complex transform of length `n / 2` of the pairs of `x` (`re`, `im`), to `lo`,
    /// with `hi` as scratch buffer (or an allocated one, as in `half_transform`).
    fn half_transform_from(&self, x: &[f64], lo: &mut [Complex], hi: &mut [Complex]) -> Result<(), Error> {
        debug_assert_eq!(x.len(), 2 * lo.len());
        // SAFETY: `Complex` is `repr(C)` with two `f64` fields, so it has the size of two `f64` and
        // the alignment of one; `x` has `2 * lo.len()` values, which are `lo.len()` complex values,
        // and the shared view lives only for this call while `x` is borrowed.
        let pairs = unsafe { std::slice::from_raw_parts(x.as_ptr().cast::<Complex>(), x.len() / 2) };
        if self.half.scratch_fits(hi.len()) {
            self.half.process_from(pairs, lo, hi, Direction::Forward, Scale::None)
        } else {
            let mut scratch = vec![Complex::default(); self.half.scratch_len()];
            self.half.process_from(pairs, lo, &mut scratch, Direction::Forward, Scale::None)
        }
    }

    /// The complex transform of length `n / 2` on `lo`, with `hi` (`n / 2` values) as its scratch
    /// buffer; a Bluestein plan (D45) needs more, and gets a buffer allocated for the call (D53).
    fn half_transform(&self, lo: &mut [Complex], hi: &mut [Complex], dir: Direction) -> Result<(), Error> {
        if self.half.scratch_fits(hi.len()) {
            self.half.process(lo, hi, dir, Scale::None)
        } else {
            let mut scratch = vec![Complex::default(); self.half.scratch_len()];
            self.half.process(lo, &mut scratch, dir, Scale::None)
        }
    }

    /// Shortest length that `with_threads` runs on two or more threads (D118): 2^18, one step above
    /// `2 * ComplexFft::THREADS_MIN_LEN`, as the real FFT of 2^17 gained little from threads and lost on 24.
    pub const THREADS_MIN_LEN: usize = 1 << 18;

    /// The fewest threads (two or more) with which `with_threads` runs a length `n` on threads (D118): those of
    /// its half plan, `ComplexFft::min_threads(n / 2)`, from `THREADS_MIN_LEN`, except 6 at 2^18, where the half
    /// plan's 5 made the inverse 1.11x slower (D149, B98); `None` below it.
    pub const fn min_threads(n: usize) -> Option<usize> {
        if n == Self::THREADS_MIN_LEN {
            Some(6)
        } else if n > Self::THREADS_MIN_LEN {
            ComplexFft::min_threads(n / 2)
        } else {
            None
        }
    }

    /// The same plan with the complex transform of length `n / 2` on `threads` threads, where that
    /// is faster (CFFT-16, RFFT-14): for two or more threads where `threads >= min_threads(n)`, as
    /// `ComplexFft::with_threads` on the half plan; for one thread as `ComplexFft::with_threads(1)` on it.
    /// The split steps run on the same threads. Other lengths and counts, and `threads = 0`, stay on the
    /// plain plan.
    pub fn with_threads(mut self, threads: usize) -> Self {
        let pays = threads == 1 || Self::min_threads(self.n).is_some_and(|m| threads >= m);
        self.half = self.half.with_threads(if pays { threads } else { 0 });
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
        let yp = Shared(y.as_mut_ptr());
        if self.n <= SPLIT_SCALAR_MAX {
            // With SSE2 (any plan but a scalar one on x86-64), the packed form of the same split (D142).
            #[cfg(target_arch = "x86_64")]
            if self.n >= 4 && self.half.isa() != Isa::Scalar {
                // SAFETY: the instruction sets of these plans include SSE2, part of the x86-64 baseline;
                // `yp` is `y`, of `n` values, borrowed for this call and used on this thread only.
                unsafe {
                    if f == 1.0 {
                        crate::sse2::real_split_fwd_all::<false>(yp.0, self.n, &self.u, f);
                    } else {
                        crate::sse2::real_split_fwd_all::<true>(yp.0, self.n, &self.u, f);
                    }
                }
                return Ok(());
            }
            // SAFETY: `yp` is `y`, of `n` values, borrowed for this call and used on this thread only.
            unsafe { self.split_fwd_bins(yp, 0..m / 2 + 1, f) };
            return Ok(());
        }
        // SAFETY: as above; bin 0 is done before the others, which do not touch its indices.
        unsafe { self.split_fwd_bins(yp, 0..1, f) };
        // The bins 1 to m / 2 in pieces, one per thread of the half plan (D106); a piece starts at an
        // odd bin, as the AVX2 pairs do.
        let ks = 1..m / 2 + 1;
        let pieces = self.split_pieces(ks.len());
        let piece = |i: usize| {
            let start = ks.start + i * pieces.1;
            start..(start + pieces.1).min(ks.end)
        };
        // on the kept threads of the half plan (D109)
        self.half.run_pieces(pieces.0, &|i| {
            // SAFETY: the pieces are disjoint ranges of bins below m / 2 + 1, so they read and write
            // disjoint indices of `y` (`k`, `m - k`, `m + k`, `n - k`, see `real_split_fwd_pairs`); each
            // piece runs once, and `run_pieces` returns only when all have, while `y` is borrowed.
            unsafe { self.split_fwd_piece(yp, piece(i), f) }
        });
        Ok(())
    }

    /// The number of pieces of `len` bins for the split, and the size of each (even): one piece per
    /// thread of the half plan, and one without threads (D106).
    fn split_pieces(&self, len: usize) -> (usize, usize) {
        let threads = self.half.threads().max(1);
        let size = len.div_ceil(threads).next_multiple_of(2).max(2);
        (len.div_ceil(size), size)
    }

    /// The forward split for the bins of `ks` (`ks.start` odd): pairs with AVX2 where the plan has it,
    /// then one at a time.
    ///
    /// # Safety
    /// `yp` points to the `n` values of `y`; nothing else reads or writes the indices of the bins of
    /// `ks` (`k`, `m - k`, `m + k`, `n - k`) during the call.
    unsafe fn split_fwd_piece(&self, yp: Shared, ks: std::ops::Range<usize>, f: f64) {
        #[cfg(target_arch = "x86_64")]
        let k = match self.half.isa() {
            // SAFETY: a plan has these instruction sets only if the CPU has their features; `yp` and
            // the bins of `ks` as the caller guarantees.
            Isa::Avx2 if f == 1.0 => unsafe { crate::avx2::plain::real_split_fwd_pairs::<false>(yp.0, self.n, &self.u, f, ks.clone()) },
            Isa::Avx2 => unsafe { crate::avx2::plain::real_split_fwd_pairs::<true>(yp.0, self.n, &self.u, f, ks.clone()) },
            Isa::Avx2Fma if f == 1.0 => unsafe { crate::avx2::fused::real_split_fwd_pairs::<false>(yp.0, self.n, &self.u, f, ks.clone()) },
            Isa::Avx2Fma => unsafe { crate::avx2::fused::real_split_fwd_pairs::<true>(yp.0, self.n, &self.u, f, ks.clone()) },
            Isa::Avx512 if f == 1.0 => unsafe { crate::avx2::evex::real_split_fwd_pairs::<false>(yp.0, self.n, &self.u, f, ks.clone()) },
            Isa::Avx512 => unsafe { crate::avx2::evex::real_split_fwd_pairs::<true>(yp.0, self.n, &self.u, f, ks.clone()) },
            _ => ks.start,
        };
        #[cfg(not(target_arch = "x86_64"))]
        let k = ks.start;
        // SAFETY: the bins left of `ks`, under the same guarantee.
        unsafe { self.split_fwd_bins(yp, k..ks.end, f) };
    }

    /// The split step of the forward transform for the bins `k` of `ks` and their mirrors, one at
    /// a time (D122, the formula of the C++ library): with `a = Z[k]`, `b = conj Z[M-k]` and
    /// `c = u[k] (a - b)`, `X[k] = a - c` and `X[M-k] = conj(b + c)`, both times the scale `f`
    /// (skipped when it is 1, which changes no bit). That is `X[k] = (a + b) / 2 + w (a - b) (-i / 2)`.
    ///
    /// # Safety
    /// `yp` points to the `n` values of `y`, and `ks` is below `m / 2 + 1`; nothing else reads or
    /// writes the indices `k`, `m - k`, `m + k`, `n - k` of the bins of `ks` during the call.
    unsafe fn split_fwd_bins(&self, yp: Shared, ks: std::ops::Range<usize>, f: f64) {
        let (n, m) = (self.n, self.n / 2);
        debug_assert!(ks.end <= m / 2 + 1);
        let y = yp.0;
        for k in ks {
            // SAFETY: `k <= m / 2`, so every index is below `n`; they are this call's alone.
            unsafe {
                let (a, b) = (*y.add(k), (*y.add(if k == 0 { 0 } else { m - k })).conj());
                let c = self.u[k] * (a - b);
                let (mut lo, mut hi) = (a - c, (b + c).conj());
                if f != 1.0 {
                    (lo, hi) = (lo.scale(f), hi.scale(f));
                }
                *y.add(k) = lo;
                *y.add(m - k) = hi;
                if k > 0 {
                    *y.add(n - k) = lo.conj();
                    *y.add(m + k) = hi.conj();
                }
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
        // complex transform of length M, which gives `x[2n] + i x[2n+1]`; in pieces, one per thread
        // of the half plan (D106), each its own part of both halves, so no piece sees another's
        // On one thread the split and the copy run whole, without the pieces, whose sizes cost three integer
        // divisions (D142).
        let one = self.half.threads() == 1;
        {
            let (lo, hi) = x.split_at_mut(m);
            if one {
                self.split_inv_piece(lo, hi, &self.twiddle[..m], f);
            } else {
                let size = self.split_pieces(m).1;
                let jobs = lo.chunks_mut(size).zip(hi.chunks(size)).zip(self.twiddle[..m].chunks(size));
                self.on_threads(jobs, |((lo, hi), w)| self.split_inv_piece(lo, hi, w, f));
            }
        }
        let (lo, hi) = x.split_at_mut(m);
        self.half_transform(lo, hi, Direction::Inverse)?;
        // `x[2n] + i x[2n+1]` is `lo[n]`: the same memory as `y`, so a plain copy (D121)
        let z = values(lo);
        if one {
            y.copy_from_slice(z);
        } else {
            let size = 2 * self.split_pieces(m).1;
            self.on_threads(y.chunks_mut(size).zip(z.chunks(size)), |(out, z)| out.copy_from_slice(z));
        }
        Ok(())
    }

    /// Runs `f` on every job, on the kept threads of the half plan when there is more than one job
    /// (D106, D109); each job is taken once from its slot.
    fn on_threads<J: Send>(&self, jobs: impl Iterator<Item = J>, f: impl Fn(J) + Sync) {
        if self.half.threads() == 1 {
            // one thread: the jobs in order, without the slots (D121)
            jobs.for_each(f);
            return;
        }
        let jobs: Vec<std::sync::Mutex<Option<J>>> = jobs.map(|j| std::sync::Mutex::new(Some(j))).collect();
        self.half.run_pieces(jobs.len(), &|p| {
            if let Some(job) = jobs[p].lock().unwrap_or_else(|e| e.into_inner()).take() {
                f(job);
            }
        });
    }

    /// The inverse split of one piece: `lo[k] = ((lo[k] + hi[k]) + i (lo[k] - hi[k]) conj(w[k])) * f`.
    fn split_inv_piece(&self, lo: &mut [Complex], hi: &[Complex], w: &[Complex], f: f64) {
        // pairs of bins at once with AVX2 (a piece has an even length but maybe the last), the scalar
        // loop for the rest
        #[cfg(target_arch = "x86_64")]
        let pairs = lo.len() & !1;
        #[cfg(target_arch = "x86_64")]
        let done = match self.half.isa() {
            // SAFETY: a plan has these instruction sets only if the CPU has their features.
            Isa::Avx2 => {
                unsafe { crate::avx2::plain::real_split_inv(&mut lo[..pairs], &hi[..pairs], &w[..pairs], f) };
                pairs
            }
            Isa::Avx2Fma => {
                unsafe { crate::avx2::fused::real_split_inv(&mut lo[..pairs], &hi[..pairs], &w[..pairs], f) };
                pairs
            }
            Isa::Avx512 => {
                unsafe { crate::avx2::evex::real_split_inv(&mut lo[..pairs], &hi[..pairs], &w[..pairs], f) };
                pairs
            }
            _ => 0,
        };
        #[cfg(not(target_arch = "x86_64"))]
        let done = 0;
        for k in done..lo.len() {
            let (a, b) = (lo[k], hi[k]);
            let (s, d) = (a + b, (a - b) * w[k].conj());
            lo[k] = Complex::new(s.re - d.im, s.im + d.re).scale(f);
        }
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
