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
        // From 2^21 the strided rows bypass the cache (D112, after D58 and D59 of the C++ library): they are
        // not read again in this phase. That pays only for rows that start on a 64-byte line, so the strips
        // start at the column `o` (`o1` in `y`, `o2` in `x`) that puts every row of the buffer on a line. Below
        // 2^21 one thread puts the rows 16 bytes past a line, where plain stores were fastest; several
        // threads keep the strips at column 0 (B65).
        let stream = cfg!(target_arch = "x86_64") && n >= STREAM_MIN && c.is_multiple_of(4);
        let (o1, o2) = if stream || self.threads == 1 { (grid(y.as_ptr(), c, stream), grid(x.as_ptr(), c, stream)) } else { (0, 0) };

        // Thread `w` does the columns `w * cols1 ..` of phase 1 and `w * cols2 ..` of phase 2, with the
        // barrier between: one call of the pool for both phases (D107, D108).
        let work = |w: usize| {
            let tile_len = m.max(r) * c;
            let mut t1 = vec![Complex::default(); tile_len];
            let mut t2 = vec![Complex::default(); tile_len];

            // Phase 1: strips of `c` values `r`, the columns `a .. a + c` (mod `r`, only the last strip
            // wraps) with `a = o1 + j c`; `y[k r + a ..]` gets the transform of length `m`. Reads: the input,
            // which no thread writes in phase 1. Writes: the columns of the strips `w * cols1 / c ..` of the
            // `m` rows of `y` (rows of `r`), this thread's alone: different strips have different columns.
            let (t1m, t2m) = (&mut t1[..m * c], &mut t2[..m * c]);
            for r0 in (w * cols1..((w + 1) * cols1).min(r)).step_by(c) {
                let a = o1 + r0;
                // the strip's columns `a .. a + p` and, for the last strip, `0 .. c - p`
                let p = c.min(r - a);
                for (mi, tile_row) in t1m.chunks_exact_mut(c).enumerate() {
                    // SAFETY: `a + p <= r` and `c - p <= a`, so both pieces lie in row `mi`, inside `n`; the
                    // input is not written in phase 1.
                    if p == c {
                        tile_row.copy_from_slice(unsafe { input.slice(r * mi + a, c) });
                    } else {
                        tile_row[..p].copy_from_slice(unsafe { input.slice(r * mi + a, p) });
                        tile_row[p..].copy_from_slice(unsafe { input.slice(r * mi, c - p) });
                    }
                }
                self.plan_m.stockham_pow2(t1m, t2m, inverse, None, m, None);
                for (k, tile_row) in t1m.chunks_exact(c).enumerate() {
                    // SAFETY: as for the gather, in row `k` of `y`; these columns are this thread's in phase 1.
                    store_row(unsafe { yp.slice_mut(k * r + a, p) }, &tile_row[..p], stream);
                    if p < c {
                        store_row(unsafe { yp.slice_mut(k * r, c - p) }, &tile_row[p..], stream);
                    }
                }
            }
            // the streamed stores are seen by the other threads only after a fence (D112)
            fence(stream);
            // everything phase 1 wrote is seen by phase 2, and nothing reads `x` as input any more
            barrier.wait();

            // Phase 2: strips of `c` values `k`, the columns `a .. a + c` (mod `m`) with `a = o2 + j c`;
            // `x[k + q m]` gets the transform of length `r`. Reads: `y`, which no thread writes in phase 2.
            // Writes: the columns of the strips `w * cols2 / c ..` of the `r` rows of `x` (rows of `m`), this
            // thread's alone.
            let (t1r, t2r) = (&mut t1[..r * c], &mut t2[..r * c]);
            for k0 in (w * cols2..((w + 1) * cols2).min(m)).step_by(c) {
                let a = o2 + k0;
                let p = c.min(m - a);
                for b in 0..c {
                    let k = (a + b) & (m - 1);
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
                    // SAFETY: `a + p <= m` and `c - p <= a`: both pieces lie in row `q` of `x`, inside `n`;
                    // these columns are this thread's in phase 2.
                    store_row(unsafe { xp.slice_mut(q * m + a, p) }, &tile_row[..p], stream);
                    if p < c {
                        store_row(unsafe { xp.slice_mut(q * m, c - p) }, &tile_row[p..], stream);
                    }
                }
            }
        };
        // ... and by the caller after the call
        let work = |w: usize| {
            work(w);
            fence(stream);
        };
        self.pool.run(&work);
    }
}

/// The shortest length whose strided rows bypass the cache, on any number of threads (D112).
const STREAM_MIN: usize = 1 << 21;

/// The first column of the strips (`0 .. 4`) for a buffer at `p` with strips of `c` values: rows that start
/// on a 64-byte line with `stream`, else 16 bytes past one (D112). A row of the buffer starts at a multiple
/// of `c` values (64 bytes for `c = 4`) plus the strip's first column, so only `p` and `o` decide its line.
/// 0 when `c` is not a multiple of 4 or the buffer is not 16-byte aligned.
fn grid(p: *const Complex, c: usize, stream: bool) -> usize {
    let p = p as usize;
    if !c.is_multiple_of(4) || !p.is_multiple_of(16) {
        return 0;
    }
    let u = p % 64 / 16;
    (if stream { 4 - u } else { 5 - u }) % 4
}

/// `dst.copy_from_slice(src)`; with `stream` (x86-64) the whole 64-byte lines of `dst` are written with
/// non-temporal stores, which do not read the line or keep it in the cache, and the ends plainly (D112).
/// The plain copy stays inline; the streamed one is a function of its own, so that it does not change how
/// the copies of the plain path are compiled.
#[inline(always)]
fn store_row(dst: &mut [Complex], src: &[Complex], stream: bool) {
    #[cfg(target_arch = "x86_64")]
    if stream {
        return stream_row(dst, src);
    }
    let _ = stream;
    dst.copy_from_slice(src);
}

/// The streamed copy of `store_row`.
#[cfg(target_arch = "x86_64")]
#[inline(never)]
fn stream_row(dst: &mut [Complex], src: &[Complex]) {
    let p = dst.as_ptr() as usize;
    // values to the first line boundary (a value is 16 bytes; at 8-byte alignment nothing is streamed)
    let head = if p.is_multiple_of(16) { (64 - p % 64) % 64 / 16 } else { dst.len() };
    let head = head.min(dst.len());
    let lines = (dst.len() - head) / 4;
    dst[..head].copy_from_slice(&src[..head]);
    // SAFETY: SSE2 is part of the x86-64 baseline, so `_mm_stream_pd` needs no run-time check; each store
    // writes 16 bytes at `dst[head + 2 i]`'s address, 16-byte aligned (it starts a 64-byte line and steps by
    // 16), inside `dst`, which `dst` borrows mutably; `src` is read inside its length.
    unsafe {
        use std::arch::x86_64::{_mm_loadu_pd, _mm_stream_pd};
        let (d, s) = (dst.as_mut_ptr().add(head).cast::<f64>(), src.as_ptr().add(head).cast::<f64>());
        for i in 0..lines * 4 {
            _mm_stream_pd(d.add(2 * i), _mm_loadu_pd(s.add(2 * i)));
        }
    }
    let done = head + lines * 4;
    dst[done..].copy_from_slice(&src[done..]);
}

/// Orders the non-temporal stores of this thread before its later stores (and the barrier or the end of the
/// call that follows): `sfence` with `stream` on x86-64.
#[inline]
fn fence(stream: bool) {
    #[cfg(target_arch = "x86_64")]
    if stream {
        // SAFETY: SSE is part of the x86-64 baseline; the fence reads and writes no memory.
        unsafe { std::arch::x86_64::_mm_sfence() };
    }
    let _ = stream;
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

    /// D112: the streamed copy writes what the plain one does, at every alignment and length, and with no
    /// whole line (8-byte aligned, or too short).
    #[test]
    fn a_streamed_row_is_the_plain_row() {
        use super::store_row;
        use crate::Complex;
        let src: Vec<Complex> = (0..40).map(|i| Complex::new(i as f64, -(i as f64))).collect();
        // f64 storage at offsets of 8 bytes, to get every alignment mod 64 for the rows
        let mut buf = vec![0.0f64; 2 * 48 + 8];
        for byte_off in (0..64).step_by(8) {
            for len in [1, 3, 4, 5, 8, 16, 17, 33] {
                let base = buf.as_mut_ptr() as usize;
                let shift = (byte_off + 64 - base % 64) % 64 / 8;
                buf.iter_mut().for_each(|v| *v = f64::NAN);
                // SAFETY (test): `shift + 2 len <= 8 + 66 < buf.len()`; Complex is two f64 (repr(C)), and the
                // slice is 8-byte aligned as `store_row` allows.
                let dst = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().add(shift).cast::<Complex>(), len) };
                store_row(dst, &src[..len], true);
                super::fence(true);
                assert_eq!(&dst[..], &src[..len], "offset {byte_off}, length {len}");
            }
        }
    }

    /// D112: the first column puts every row on a 64-byte line with streamed stores and 16 bytes past one
    /// without, for each 16-byte position of the buffer; 0 for strips of fewer than 4 values or a buffer
    /// that is not 16-byte aligned.
    #[test]
    fn the_strips_start_where_the_rows_fall_on_the_line() {
        use super::grid;
        use crate::Complex;
        for base in [0usize, 16, 32, 48] {
            for c in [4, 8, 16] {
                let p = (4096 + base) as *const Complex;
                let o1 = grid(p, c, true);
                let o2 = grid(p, c, false);
                assert!(o1 < 4 && o2 < 4);
                assert_eq!((base + 16 * o1) % 64, 0, "base {base} c {c}");
                assert_eq!((base + 16 * o2) % 64, 16, "base {base} c {c}");
            }
        }
        assert_eq!(grid(4112 as *const Complex, 2, true), 0);
        assert_eq!(grid(4104 as *const Complex, 8, true), 0);
    }
}

