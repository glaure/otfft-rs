//! Two-phase transform on several threads (D46, D48), after the C++ `TwoPhase` class (its D35).
//!
//! `N = R M`, input `x[R m + r]` with `m < M`, `r < R`. With `F_r` the transform of length `M` of
//! `x[R m + r]` over `m`, the bins `k + q M` are
//! `X[k + q M] = sum over r of W_R^(r q) (W_N^(r k) F_r[k])`.
//!
//! Phase 1 takes a strip of `C` neighbouring `r`, gathers them into a tile of `M C` values (the
//! pieces of `C` values are contiguous in `x`), runs the stages of the plan on the tile (`C`
//! interleaved transforms of length `M`) and stores the rows into `y[k R + r]`. Phase 2 takes a
//! strip of `C` neighbouring `k`, multiplies `y[k R + r]` by `W_N^(r k)` (and the scale) while it
//! gathers them into a tile, runs `C` interleaved transforms of length `R`, and stores the pieces
//! into `x[k + q M]`. Each phase reads and writes the data once, and the tiles stay in the cache.
//!
//! Both phases run in one call of the plan's threads (`Pool`, kept between calls, D108; one
//! `thread::scope` before), with a `Barrier` between them (D107): thread `w` takes the
//! strips of its column block in phase 1, waits until every thread has written `y`, then takes its
//! block of `k` in phase 2. The threads share raw pointers to `x` and `y` (`Shared`) and index the rows
//! directly instead of cutting them into lists of slices; the access rules that make this sound are at
//! `TwoPhase::run`.

use crate::pool::Pool;
use crate::{Complex, ComplexFft, Kernel};

/// The data of a threaded plan: the shape and the plans of the two tiles.
#[derive(Clone, Debug)]
pub(crate) struct TwoPhase {
    threads: usize,
    /// Child length and number of children, `n = m r`.
    m: usize,
    r: usize,
    /// Strip width: values in a piece of a strided row.
    c: usize,
    /// Plans of length `m c` and `r c`: the instruction set of the whole plan, and its class or the
    /// default class of the tile length (D111).
    plan_m: ComplexFft,
    plan_r: ComplexFft,
    /// `exp(-2 pi i j m / n)` for `j < r`: with the first `m` entries of the plan's table, `W_N^e` for
    /// `e < n` is the product of two entries, so phase 2 reads two small tables, not one of `n` entries.
    hi: Vec<Complex>,
    /// Threads per phase: columns per thread in phase 1 and phase 2, and the number of threads.
    cols1: usize,
    cols2: usize,
    workers: usize,
    /// The threads besides the caller's, kept between calls (D108).
    pool: Pool,
}

/// `(log2 M, C)` for `n = 2^log2n`: the table of the C++ library for 2^16 to 2^24 (its `Shape`, tiles of
/// at most 2^13 values), `M` the larger half and `C = 4` otherwise, with `C` at most `M` and `R`.
fn shape(log2n: u32, threads: usize) -> (u32, usize) {
    let (logm, c) = match log2n {
        16 => (8, 4),
        17 | 18 => (9, 4),
        19 if threads == 1 => (9, 8),
        19 => (10, 4),
        20 => (10, 8),
        21 if threads == 1 => (10, 16),
        22 if threads == 1 => (11, 16),
        21 => (10, 4),
        22 | 23 => (11, 4),
        24.. => (12, 4),
        _ => (log2n.div_ceil(2), 4),
    };
    let r = 1usize << (log2n - logm);
    (logm, c.min(1 << logm).min(r))
}

/// A pointer to one of the buffers of a call, shared by its threads (D107). Which thread may read or
/// write which values, and when, is said in `TwoPhase::run`.
#[derive(Clone, Copy)]
struct Shared(*mut Complex);

// SAFETY: used only inside `TwoPhase::run`, while the buffers are borrowed for the call, by threads that
// the call's threads, which `Pool::run` waits for before it returns; the rules of access are in `run`.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    /// `len` values from `at`.
    ///
    /// # Safety
    /// `at + len` is inside the buffer, and no other thread writes these values while the slice lives.
    unsafe fn slice<'a>(self, at: usize, len: usize) -> &'a [Complex] {
        // SAFETY: as the caller guarantees.
        unsafe { std::slice::from_raw_parts(self.0.add(at), len) }
    }

    /// `len` values from `at`, to write.
    ///
    /// # Safety
    /// `at + len` is inside the buffer, and no other thread reads or writes these values while the
    /// slice lives.
    #[allow(clippy::mut_from_ref)]
    unsafe fn slice_mut<'a>(self, at: usize, len: usize) -> &'a mut [Complex] {
        // SAFETY: as the caller guarantees.
        unsafe { std::slice::from_raw_parts_mut(self.0.add(at), len) }
    }
}

impl TwoPhase {
    /// For a power of two `n` of at least 4. The tile plans have the instruction set of `plan`, and its
    /// class if it was chosen, else the class `new` picks for the tile length (D111).
    pub(crate) fn new(plan: &ComplexFft, threads: usize) -> Self {
        let n = plan.n;
        let (logm, c) = shape(n.trailing_zeros(), threads);
        let (m, r) = (1usize << logm, n >> logm);
        // a plan of `new` gets the class `new` picks for the tile length (D111: the tiles are in the
        // cache, where `Dif8`, the class of the long plain plan, is slow); a chosen class is kept
        let kernel = |len| if plan.default_kernel { Kernel::default_for_isa(len, plan.isa) } else { plan.kernel };
        let tile = |len| ComplexFft::with_kernel_isa(len, kernel(len), plan.isa).expect("tile plan");
        // strips per thread, in whole strips: the columns each thread does in a phase
        let per = |strips: usize| strips.div_ceil(threads.clamp(1, strips)) * c;
        let (cols1, cols2) = (per(r / c), per(m / c));
        let workers = r.div_ceil(cols1).max(m.div_ceil(cols2));
        TwoPhase {
            threads,
            m,
            r,
            c,
            plan_m: tile(m * c),
            plan_r: tile(r * c),
            hi: (0..r).map(|j| plan.twiddle[j * m]).collect(),
            cols1,
            cols2,
            workers,
            pool: Pool::new(workers - 1),
        }
    }

    pub(crate) fn threads(&self) -> usize {
        self.threads
    }

    /// Runs `f(0)` to `f(pieces - 1)` on the plan's kept threads (D109): thread `i` takes the pieces
    /// `i`, `i + w`, ... of the `w` threads (the caller's one of them).
    pub(crate) fn run_pieces(&self, pieces: usize, f: &(dyn Fn(usize) + Sync)) {
        let w = self.workers;
        self.pool.run(&|i| (i..pieces).step_by(w).for_each(f));
    }

    /// Transform of `x` with `y` as work space; `twiddle` is the table of the whole plan
    /// (`exp(-2 pi i k / n)`; only its first `m` entries are read) and `factor` the scale. With
    /// `src` the input is read from it and `x` is only written.
    pub(crate) fn run(&self, twiddle: &[Complex], src: Option<&[Complex]>, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>) {
        let (m, r, c) = (self.m, self.r, self.c);
        let n = m * r;
        assert!(x.len() >= n && y.len() >= n && src.is_none_or(|s| s.len() >= n));
        let (cols1, cols2, workers) = (self.cols1, self.cols2, self.workers);
        let k_scale = factor.unwrap_or(1.0);
        let hi: Vec<Complex> = self.hi.iter().map(|w| w.scale(k_scale)).collect();
        let hi = &hi[..];
        let lo = &twiddle[..m];
        let logm = m.trailing_zeros();
        let (xp, yp) = (Shared(x.as_mut_ptr()), Shared(y.as_mut_ptr()));
        // phase 1 only reads the input; with no `src` it is `x`, which phase 2 writes after the barrier
        let input = Shared(src.map_or(xp.0, |s| s.as_ptr().cast_mut()));
        let barrier = std::sync::Barrier::new(workers);

        // Thread `w` does the columns `w * cols1 ..` of phase 1 and `w * cols2 ..` of phase 2, with the
        // barrier between: one call of the pool for both phases (D107, D108).
        let work = |w: usize| {
            let tile_len = m.max(r) * c;
            let mut t1 = vec![Complex::default(); tile_len];
            let mut t2 = vec![Complex::default(); tile_len];

            // Phase 1: strips of `c` values `r`; `y[k r + r0 ..]` gets the transform of length `m`.
            // Reads: the input, which no thread writes in phase 1. Writes: the columns
            // `w * cols1 .. (w + 1) * cols1` of the `m` rows of `y` (rows of `r`), this thread's alone.
            let (t1m, t2m) = (&mut t1[..m * c], &mut t2[..m * c]);
            for r0 in (w * cols1..((w + 1) * cols1).min(r)).step_by(c) {
                for (mi, tile_row) in t1m.chunks_exact_mut(c).enumerate() {
                    // SAFETY: `r mi + r0 + c <= r m = n`; the input is not written in phase 1.
                    tile_row.copy_from_slice(unsafe { input.slice(r * mi + r0, c) });
                }
                self.plan_m.stockham_pow2(t1m, t2m, inverse, None, m, None);
                for (k, tile_row) in t1m.chunks_exact(c).enumerate() {
                    // SAFETY: `k r + r0 + c <= n`; these columns are this thread's in phase 1.
                    unsafe { yp.slice_mut(k * r + r0, c) }.copy_from_slice(tile_row);
                }
            }
            // everything phase 1 wrote is seen by phase 2, and nothing reads `x` as input any more
            barrier.wait();

            // Phase 2: strips of `c` values `k`; `x[k + q m]` gets the transform of length `r`.
            // Reads: `y`, which no thread writes in phase 2. Writes: the columns
            // `w * cols2 .. (w + 1) * cols2` of the `r` rows of `x` (rows of `m`), this thread's alone.
            let (t1r, t2r) = (&mut t1[..r * c], &mut t2[..r * c]);
            for k0 in (w * cols2..((w + 1) * cols2).min(m)).step_by(c) {
                for b in 0..c {
                    let k = k0 + b;
                    // SAFETY: `(k + 1) r <= m r = n`; `y` is not written in phase 2.
                    let row = unsafe { yp.slice(k * r, r) };
                    for (ri, v) in row.iter().enumerate() {
                        let e = ri * k;
                        let tw = hi[e >> logm] * lo[e & (m - 1)];
                        let tw = if inverse { tw.conj() } else { tw };
                        t1r[b + c * ri] = *v * tw;
                    }
                }
                self.plan_r.stockham_pow2(t1r, t2r, inverse, None, r, None);
                for (q, tile_row) in t1r.chunks_exact(c).enumerate() {
                    // SAFETY: `q m + k0 + c <= r m = n`; these columns are this thread's in phase 2.
                    unsafe { xp.slice_mut(q * m + k0, c) }.copy_from_slice(tile_row);
                }
            }
        };
        self.pool.run(&work);
    }
}

#[cfg(test)]
mod tests {
    use crate::{ComplexFft, Kernel};

    /// D111: a plan of `new` runs its tiles with the class `new` picks for the tile length; a plan with a
    /// chosen class keeps that class in its tiles.
    #[test]
    fn the_tiles_of_a_new_plan_take_the_class_of_their_length() {
        for log2 in [19, 20, 21, 22] {
            let plan = ComplexFft::new(1 << log2).unwrap().with_threads_from(2, 0);
            let tp = plan.threaded.as_ref().expect("two-phase");
            for tile in [&tp.plan_m, &tp.plan_r] {
                assert_eq!(tile.kernel, Kernel::default_for_isa(tile.n, plan.isa), "2^{log2}");
            }
            let chosen = ComplexFft::with_kernel_isa(1 << log2, Kernel::Dit8, plan.isa).unwrap().with_threads_from(2, 0);
            let tp = chosen.threaded.as_ref().expect("two-phase");
            assert!(tp.plan_m.kernel == Kernel::Dit8 && tp.plan_r.kernel == Kernel::Dit8, "2^{log2}");
        }
    }
}
