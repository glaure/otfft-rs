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
#[cfg(target_arch = "x86_64")]
use crate::Isa;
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
    /// Whether the strided pieces of 8 and 16 values are copied in a tight loop where the rows start on a line: at
    /// most one thread per core of the CPUs the process may use (D150); unknown cores count as one.
    wide_tight: bool,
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
        // the C++ library's shape again (D150): with the strided copies as tight loops it is faster than the strips
        // of 16 of D115 on 2 to 24 threads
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
            wide_tight: threads <= crate::affinity::cores(usize::MAX).map_or(1, |c| c.len()),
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
        let barrier = SpinBarrier::new(workers);
        // From 2^21 the strided rows bypass the cache (D112, after D58 and D59 of the C++ library): they are
        // not read again in this phase. That pays only for rows that start on a 64-byte line, so the strips
        // start at the column `o` (`o1` in `y`, `o2` in `x`) that puts every row of the buffer on a line. Below
        // 2^21 one thread puts the rows 16 bytes past a line, where plain stores were fastest; several
        // threads keep the strips at column 0 (B65).
        #[cfg(target_arch = "x86_64")]
        let avx = matches!(self.plan_r.isa, Isa::Avx2 | Isa::Avx2Fma);
        let stream = cfg!(target_arch = "x86_64") && n >= STREAM_MIN && c.is_multiple_of(4);
        // Several threads below 2^21 put the rows on a line too (D148): a piece of 4 values then is one line, not
        // two; phase 1 reads the input and writes `y` at the same columns, and `ComplexFft::work` gives `y` the
        // position of `x` in its line. A thread with more than `LINE_MAX_SHARE` values keeps the place of one
        // thread (2^20 on 2 and 3 threads: 1.1x to 1.3x of the time on a line).
        let on_line = stream || (self.threads > 1 && n / self.threads <= LINE_MAX_SHARE);
        let (o1, o2) = if on_line && !stream {
            (grid(input.0, c, true), grid(x.as_ptr(), c, true))
        } else {
            (grid(y.as_ptr(), c, stream), grid(x.as_ptr(), c, stream))
        };
        // The strided pieces of a strip that does not wrap are copied in a tight loop (`copy_rows`, D150; the streamed
        // stores with `copy_rows_to`, D151) where the rows start on a line; 16 bytes past one (one thread below 2^21, more than `LINE_MAX_SHARE` values a
        // thread) the copies of 8 and 16 values were slower that way (2^19 on one thread 1.4x, 2^20 on 1 and 2
        // threads 1.2x to 1.3x), so those keep the copies of slices, and so do pieces of 8 and 16 with more
        // threads than cores (`wide_tight`; 2^20 on 16 to 24 threads of 12 cores 1.05x to 1.10x).
        let tight = on_line && (c == 4 || self.wide_tight);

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
                // SAFETY: with `p == c`, `a + c <= r`: piece `mi` of the input, `r mi + a .. + c`, lies in row `mi`,
                // inside `n`; piece `mi` of the tile, `mi c .. + c`, inside its `m c` values; the input is not
                // written in phase 1 and the tile is this thread's.
                let copied = p == c && tight && unsafe { copy_rows(t1m.as_mut_ptr(), c, input.0.add(a), r, m, c) };
                if !copied {
                    for (mi, tile_row) in t1m.chunks_exact_mut(c).enumerate() {
                        // SAFETY: `a + p <= r` and `c - p <= a`, so both pieces lie in row `mi`, inside `n`; the
                        // input is not written in phase 1.
                        if p == c {
                            copy_piece(tile_row, unsafe { input.slice(r * mi + a, c) });
                        } else {
                            tile_row[..p].copy_from_slice(unsafe { input.slice(r * mi + a, p) });
                            tile_row[p..].copy_from_slice(unsafe { input.slice(r * mi, c - p) });
                        }
                    }
                }
                self.plan_m.stockham_pow2(t1m, t2m, inverse, None, m, None);
                // SAFETY: as for the gather, piece `k` in row `k` of `y`, columns this thread's alone in phase 1
                let copied = p == c && tight && unsafe { copy_rows_to(yp.0.add(a), r, t1m.as_ptr(), c, m, c, stream) };
                if !copied {
                    for (k, tile_row) in t1m.chunks_exact(c).enumerate() {
                        // SAFETY: as for the gather, in row `k` of `y`; these columns are this thread's in phase 1.
                        store_row(unsafe { yp.slice_mut(k * r + a, p) }, &tile_row[..p], stream);
                        if p < c {
                            store_row(unsafe { yp.slice_mut(k * r, c - p) }, &tile_row[p..], stream);
                        }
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
                    let out = &mut t1r[b..];
                    #[cfg(target_arch = "x86_64")]
                    if avx {
                        // SAFETY: `avx` holds only for a plan whose instruction set is `Avx2` or `Avx2Fma`,
                        // which `with_kernel_isa` gives a plan only after `is_x86_feature_detected!("avx2")`.
                        unsafe {
                            if inverse {
                                twiddle_column_avx::<true>(row, k, hi, lo, logm, out, c);
                            } else {
                                twiddle_column_avx::<false>(row, k, hi, lo, logm, out, c);
                            }
                        }
                        continue;
                    }
                    if inverse {
                        twiddle_column::<true>(row, k, hi, lo, logm, out, c);
                    } else {
                        twiddle_column::<false>(row, k, hi, lo, logm, out, c);
                    }
                }
                self.plan_r.stockham_pow2(t1r, t2r, inverse, None, r, None);
                // SAFETY: with `p == c`, `a + c <= m`: piece `q` of `x`, `q m + a .. + c`, lies in row `q`, inside `n`,
                // columns this thread's alone in phase 2; piece `q` of the tile inside its `r c` values
                let copied = p == c && tight && unsafe { copy_rows_to(xp.0.add(a), m, t1r.as_ptr(), c, r, c, stream) };
                if !copied {
                    for (q, tile_row) in t1r.chunks_exact(c).enumerate() {
                        // SAFETY: `a + p <= m` and `c - p <= a`: both pieces lie in row `q` of `x`, inside `n`;
                        // these columns are this thread's in phase 2.
                        store_row(unsafe { xp.slice_mut(q * m + a, p) }, &tile_row[..p], stream);
                        if p < c {
                            store_row(unsafe { xp.slice_mut(q * m, c - p) }, &tile_row[p..], stream);
                        }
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

/// Copies `rows` pieces of `c` values, piece `i` from `src + i ss` to `dst + i ds`, for `c` of 4, 8 or 16, in a loop of
/// a few instructions per piece (D150); returns false, and copies nothing, for other widths.
///
/// # Safety
///
/// For every `i < rows` both pieces lie inside their buffers, the source pieces are not written during the call, and
/// no source piece overlaps a destination piece.
#[inline(always)]
unsafe fn copy_rows(dst: *mut Complex, ds: usize, src: *const Complex, ss: usize, rows: usize, c: usize) -> bool {
    #[inline(always)]
    unsafe fn rows_of<const K: usize>(dst: *mut Complex, ds: usize, src: *const Complex, ss: usize, rows: usize) {
        for i in 0..rows {
            // SAFETY: the caller's: both pieces of `K = c` values lie inside their buffers and do not overlap
            unsafe { std::ptr::copy_nonoverlapping(src.add(i * ss), dst.add(i * ds), K) };
        }
    }
    // SAFETY: the caller's, for the width `c` that each arm names
    unsafe {
        match c {
            4 => rows_of::<4>(dst, ds, src, ss, rows),
            8 => rows_of::<8>(dst, ds, src, ss, rows),
            16 => rows_of::<16>(dst, ds, src, ss, rows),
            _ => return false,
        }
    }
    true
}

/// `copy_rows`, or with `stream` the same pieces stored past the caches (`_mm_stream_pd`, D112) in a loop of a few
/// instructions per piece (D151): a call of `stream_row` per piece of 64 bytes cost about as much as the copy at
/// 2^22 on 2 and 3 threads. Returns false, and copies nothing, where `copy_rows` does, and with `stream` where `dst`
/// is not 16-byte aligned or the target is not x86-64.
///
/// # Safety
///
/// As `copy_rows`.
#[inline(always)]
unsafe fn copy_rows_to(dst: *mut Complex, ds: usize, src: *const Complex, ss: usize, rows: usize, c: usize, stream: bool) -> bool {
    if !stream {
        // SAFETY: the caller's
        return unsafe { copy_rows(dst, ds, src, ss, rows, c) };
    }
    #[cfg(target_arch = "x86_64")]
    {
        #[inline(always)]
        unsafe fn rows_of<const K: usize>(dst: *mut Complex, ds: usize, src: *const Complex, ss: usize, rows: usize) {
            use std::arch::x86_64::{_mm_loadu_pd, _mm_stream_pd};
            for i in 0..rows {
                let (d, s) = (dst.wrapping_add(i * ds).cast::<f64>(), src.wrapping_add(i * ss).cast::<f64>());
                for j in 0..K {
                    // SAFETY: SSE2 is part of the x86-64 baseline; value `j` of piece `i` lies inside both buffers
                    // (the caller's), and its address is 16-byte aligned: `dst` is, and every step is a whole number
                    // of 16-byte values
                    unsafe { _mm_stream_pd(d.add(2 * j), _mm_loadu_pd(s.add(2 * j))) };
                }
            }
        }
        if !(dst as usize).is_multiple_of(16) {
            return false;
        }
        // SAFETY: the caller's, for the width `c` that each arm names; `dst` is 16-byte aligned
        unsafe {
            match c {
                4 => rows_of::<4>(dst, ds, src, ss, rows),
                8 => rows_of::<8>(dst, ds, src, ss, rows),
                16 => rows_of::<16>(dst, ds, src, ss, rows),
                _ => return false,
            }
        }
        true
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (dst, ds, src, ss, rows, c);
        false
    }
}

/// A barrier for one use by `n` threads that spins, then yields, instead of sleeping (D148): the threads of a
/// two-phase call are all busy with the call, and the slowest one arrives within the time of a phase.
struct SpinBarrier {
    arrived: std::sync::atomic::AtomicUsize,
    n: usize,
}

impl SpinBarrier {
    fn new(n: usize) -> Self {
        SpinBarrier { arrived: std::sync::atomic::AtomicUsize::new(0), n }
    }

    /// Returns once all `n` threads have called it; what each wrote before it is seen by all after it.
    fn wait(&self) {
        use std::sync::atomic::Ordering;
        self.arrived.fetch_add(1, Ordering::AcqRel);
        let all = || self.arrived.load(Ordering::Acquire) >= self.n;
        while !crate::pool::spin_until(all) {
            std::thread::yield_now();
        }
    }
}

/// Phase 2's gather of one column `k` of a strip: `out[c ri] = row[ri] W^(ri k)` for every `ri` of `row`, with
/// `W^e = hi[e >> logm] lo[e mod m]` (`m = lo.len()`, a power of two) and its conjugate for the inverse (D113).
/// The exponent grows by `k` from one value to the next instead of being multiplied out; `ri k < r m = n`, so
/// `e >> logm < r = hi.len()`.
#[inline(always)]
fn twiddle_column<const INV: bool>(row: &[Complex], k: usize, hi: &[Complex], lo: &[Complex], logm: u32, out: &mut [Complex], c: usize) {
    let mask = lo.len() - 1;
    let mut e = 0;
    for (v, o) in row.iter().zip(out.iter_mut().step_by(c)) {
        let tw = hi[e >> logm] * lo[e & mask];
        *o = *v * if INV { tw.conj() } else { tw };
        e += k;
    }
}

/// `twiddle_column` with AVX: two values of `row` at a time (D113).
///
/// # Safety
/// The CPU must have AVX2 (`is_x86_feature_detected!("avx2")`).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn twiddle_column_avx<const INV: bool>(row: &[Complex], k: usize, hi: &[Complex], lo: &[Complex], logm: u32, out: &mut [Complex], c: usize) {
    use std::arch::x86_64::*;
    let r = row.len();
    // the values `out[c ri]`, `ri < r`, must lie in `out`
    assert!(r == 0 || c * (r - 1) < out.len(), "twiddle_column_avx: out too short");
    let mask = lo.len() - 1;
    // `a b` for two complex values in each of `a` and `b`: re = ar br - ai bi, im = ai br + ar bi
    #[inline(always)]
    fn mul(a: __m256d, b: __m256d) -> __m256d {
        // SAFETY: only called from `twiddle_column_avx`, which has AVX2
        unsafe {
            let br = _mm256_movedup_pd(b);
            let bi = _mm256_permute_pd(b, 0xF);
            _mm256_addsub_pd(_mm256_mul_pd(a, br), _mm256_mul_pd(_mm256_permute_pd(a, 0x5), bi))
        }
    }
    let conj = _mm256_set_pd(-0.0, 0.0, -0.0, 0.0);
    let (hp, lp, rp, op) = (hi.as_ptr() as *const f64, lo.as_ptr() as *const f64, row.as_ptr() as *const f64, out.as_mut_ptr() as *mut f64);
    let mut e = 0;
    let mut ri = 0;
    while ri + 2 <= r {
        let (e0, e1) = (e, e + k);
        // the indices into `hi` and `lo` are checked as in `twiddle_column`: `e1 >> logm < r = hi.len()`
        debug_assert!(e1 >> logm < hi.len());
        // SAFETY: `e0 < e1 = (ri + 1) k < r m`, so `e >> logm < hi.len()`; `e & mask < lo.len()`;
        // `ri + 1 < r = row.len()`; `c (ri + 1) < out.len()` by the assertion above.
        unsafe {
            let h = _mm256_set_m128d(_mm_loadu_pd(hp.add(2 * (e1 >> logm))), _mm_loadu_pd(hp.add(2 * (e0 >> logm))));
            let l = _mm256_set_m128d(_mm_loadu_pd(lp.add(2 * (e1 & mask))), _mm_loadu_pd(lp.add(2 * (e0 & mask))));
            let mut w = mul(l, h);
            if INV {
                w = _mm256_xor_pd(w, conj);
            }
            let v = mul(_mm256_loadu_pd(rp.add(2 * ri)), w);
            _mm_storeu_pd(op.add(2 * c * ri), _mm256_castpd256_pd128(v));
            _mm_storeu_pd(op.add(2 * c * (ri + 1)), _mm256_extractf128_pd(v, 1));
        }
        e += 2 * k;
        ri += 2;
    }
    if ri < r {
        let tw = hi[e >> logm] * lo[e & mask];
        out[c * ri] = row[ri] * if INV { tw.conj() } else { tw };
    }
}

/// The shortest length whose strided rows bypass the cache, on any number of threads (D112).
const STREAM_MIN: usize = 1 << 21;

/// The most values per thread for which several threads put the rows of their strips on a 64-byte line
/// below `STREAM_MIN` (D148); with more, the rows go 16 bytes past a line, as on one thread.
const LINE_MAX_SHARE: usize = 1 << 18;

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
    copy_piece(dst, src);
}

/// `dst.copy_from_slice(src)`, with a piece of 4 values (the strip width `c` from 2^16 to 2^18 and from 2^21,
/// 64 bytes) copied as an array: the compiler moves it in registers, where a slice of a length known only at
/// run time is a call of `memmove` per piece (42% of the cycles at 2^18 on 2 threads, D148).
#[inline(always)]
fn copy_piece(dst: &mut [Complex], src: &[Complex]) {
    if let (Ok(d), Ok(s)) = (<&mut [Complex; 4]>::try_from(&mut *dst), <&[Complex; 4]>::try_from(src)) {
        *d = *s;
    } else {
        dst.copy_from_slice(src);
    }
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

    /// D150 (after D115): 2^19 on two or more threads runs in strips of 4 with `M = 2^10`, the C++ library's shape;
    /// one thread keeps strips of 8 with `M = 2^9`.
    #[test]
    fn two_to_the_19_on_threads_runs_in_strips_of_4() {
        assert_eq!(super::shape(19, 1), (9, 8));
        for t in [2, 4, 12, 24] {
            assert_eq!(super::shape(19, t), (10, 4), "{t} threads");
        }
    }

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

    /// D113: the AVX version of phase 2's twiddle column gives the values of the scalar one, in both directions,
    /// for odd and even row lengths, every strip width and exponents that wrap around `lo`.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn the_avx_twiddle_column_is_the_scalar_one() {
        use super::{twiddle_column, twiddle_column_avx};
        use crate::Complex;
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        let (logm, m, r) = (5u32, 32usize, 8usize);
        let n = m * r;
        let w = |e: usize| {
            let t = -2.0 * std::f64::consts::PI * e as f64 / n as f64;
            Complex::new(t.cos(), t.sin())
        };
        let lo: Vec<Complex> = (0..m).map(w).collect();
        let hi: Vec<Complex> = (0..r).map(|j| w(j * m)).collect();
        for len in [0usize, 1, 2, 3, 7, 8] {
            let row: Vec<Complex> = (0..len).map(|i| Complex::new(0.3 + i as f64, 1.0 - 0.7 * i as f64)).collect();
            for c in [1usize, 4, 8] {
                for k in [0usize, 1, 5, 31] {
                    for inv in [false, true] {
                        let mut a = vec![Complex::new(9.0, 9.0); c * r];
                        let mut b = a.clone();
                        if inv {
                            twiddle_column::<true>(&row, k, &hi, &lo, logm, &mut a, c);
                            // SAFETY: AVX2 was detected above.
                            unsafe { twiddle_column_avx::<true>(&row, k, &hi, &lo, logm, &mut b, c) };
                        } else {
                            twiddle_column::<false>(&row, k, &hi, &lo, logm, &mut a, c);
                            // SAFETY: AVX2 was detected above.
                            unsafe { twiddle_column_avx::<false>(&row, k, &hi, &lo, logm, &mut b, c) };
                        }
                        for (x, y) in a.iter().zip(&b) {
                            assert!((x.re - y.re).abs() < 1e-14 && (x.im - y.im).abs() < 1e-14, "len {len} c {c} k {k} inv {inv}");
                        }
                    }
                }
            }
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
    fn a_thread_that_reaches_the_barrier_late_is_waited_for() {
        use super::SpinBarrier;
        use std::sync::atomic::{AtomicUsize, Ordering};
        // D148: the others spin past `SPIN` and then yield until the last one arrives
        let barrier = SpinBarrier::new(4);
        let before = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for i in 0..4u64 {
                let (barrier, before) = (&barrier, &before);
                s.spawn(move || {
                    std::thread::sleep(crate::pool::SPIN * (3 * i as u32));
                    before.fetch_add(1, Ordering::Relaxed);
                    barrier.wait();
                    assert_eq!(before.load(Ordering::Relaxed), 4);
                });
            }
        });
    }

    #[test]
    fn the_tight_copies_of_8_values_keep_the_bits_of_the_slice_copies() {
        use super::TwoPhase;
        use crate::{Complex, ComplexFft};
        // D150: 2^20 on 4 threads runs strips of 8 with rows on a line; `wide_tight` picks the tight copies
        let n = 1 << 20;
        let plan = ComplexFft::new(n).expect("plan");
        let mut t = TwoPhase::new(&plan, 4);
        assert_eq!(t.c, 8);
        let src: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64 - 3.0, (i % 11) as f64 * 0.5)).collect();
        let out = |t: &TwoPhase, inverse| {
            let mut x = vec![Complex::new(0.0, 0.0); n];
            let mut y = vec![Complex::new(0.0, 0.0); plan.scratch_len()];
            t.run(&plan.twiddle, Some(&src), &mut x, &mut y, inverse, None);
            x.iter().map(|z| (z.re.to_bits(), z.im.to_bits())).collect::<Vec<_>>()
        };
        for inverse in [false, true] {
            t.wide_tight = true;
            let tight = out(&t, inverse);
            t.wide_tight = false;
            assert!(tight == out(&t, inverse), "inverse {inverse}");
        }
    }

    #[test]
    fn the_tight_streamed_copies_keep_the_bits_of_the_streamed_rows() {
        use super::TwoPhase;
        use crate::{Complex, ComplexFft};
        // D151: 2^21 on one thread streams its stores in strips of 16; `wide_tight` picks the tight copies
        let n = 1 << 21;
        let plan = ComplexFft::new(n).expect("plan");
        let mut t = TwoPhase::new(&plan, 1);
        assert_eq!(t.c, 16);
        let src: Vec<Complex> = (0..n).map(|i| Complex::new((i % 13) as f64 - 6.0, (i % 5) as f64 * 0.25)).collect();
        let out = |t: &TwoPhase, inverse| {
            let mut x = vec![Complex::new(0.0, 0.0); n];
            let mut y = vec![Complex::new(0.0, 0.0); plan.scratch_len()];
            t.run(&plan.twiddle, Some(&src), &mut x, &mut y, inverse, None);
            x.iter().map(|z| (z.re.to_bits(), z.im.to_bits())).collect::<Vec<_>>()
        };
        for inverse in [false, true] {
            t.wide_tight = true;
            let tight = out(&t, inverse);
            t.wide_tight = false;
            assert!(tight == out(&t, inverse), "inverse {inverse}");
        }
    }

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

