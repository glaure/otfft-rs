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
//! The threads write disjoint column blocks of the rows of `y` (phase 1) and of `x` (phase 2): the
//! rows are cut with `chunks_mut` and a thread gets its block of every row, so no `unsafe` is needed.

use crate::{Complex, ComplexFft};
use std::thread;

/// The data of a threaded plan: the shape and the plans of the two tiles.
#[derive(Clone, Debug)]
pub(crate) struct TwoPhase {
    threads: usize,
    /// Child length and number of children, `n = m r`.
    m: usize,
    r: usize,
    /// Strip width: values in a piece of a strided row.
    c: usize,
    /// Plans of length `m c` and `r c`: the class and instruction set of the whole plan.
    plan_m: ComplexFft,
    plan_r: ComplexFft,
    /// `exp(-2 pi i j m / n)` for `j < r`: with the first `m` entries of the plan's table, `W_N^e` for
    /// `e < n` is the product of two entries, so phase 2 reads two small tables, not one of `n` entries.
    hi: Vec<Complex>,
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

/// The blocks of columns of `data`, rows of `row_len`: block `b` has one slice per row, columns
/// `b * cols ..` (the last block may be shorter).
fn column_blocks(data: &mut [Complex], row_len: usize, cols: usize) -> Vec<Vec<&mut [Complex]>> {
    let mut blocks: Vec<Vec<&mut [Complex]>> = (0..row_len.div_ceil(cols)).map(|_| Vec::new()).collect();
    for row in data.chunks_mut(row_len) {
        for (b, piece) in row.chunks_mut(cols).enumerate() {
            blocks[b].push(piece);
        }
    }
    blocks
}

/// Runs `f(first_column, block)` for every block, the first on the calling thread.
fn run_blocks<F>(cols: usize, blocks: Vec<Vec<&mut [Complex]>>, f: F)
where
    F: Fn(usize, Vec<&mut [Complex]>) + Sync,
{
    let f = &f;
    thread::scope(|s| {
        let mut jobs = blocks.into_iter().enumerate();
        let first = jobs.next();
        for (b, block) in jobs {
            s.spawn(move || f(b * cols, block));
        }
        if let Some((b, block)) = first {
            f(b * cols, block);
        }
    });
}

impl TwoPhase {
    /// For a power of two `n` of at least 4. The tile plans have the class and instruction set of
    /// `plan`.
    pub(crate) fn new(plan: &ComplexFft, threads: usize) -> Self {
        let n = plan.n;
        let (logm, c) = shape(n.trailing_zeros(), threads);
        let (m, r) = (1usize << logm, n >> logm);
        let tile = |len| ComplexFft::with_kernel_isa(len, plan.kernel, plan.isa).expect("tile plan");
        TwoPhase { threads, m, r, c, plan_m: tile(m * c), plan_r: tile(r * c), hi: (0..r).map(|j| plan.twiddle[j * m]).collect() }
    }

    pub(crate) fn threads(&self) -> usize {
        self.threads
    }

    /// Transform of `x` with `y` as work space; `twiddle` is the table of the whole plan
    /// (`exp(-2 pi i k / n)`; only its first `m` entries are read) and `factor` the scale. With
    /// `src` the input is read from it and `x` is only written.
    pub(crate) fn run(&self, twiddle: &[Complex], src: Option<&[Complex]>, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>) {
        let (m, r, c) = (self.m, self.r, self.c);
        let tile_len = m.max(r) * c;
        // strips per thread, in whole strips
        let per = |strips: usize| strips.div_ceil(self.threads.clamp(1, strips)) * c;
        let k_scale = factor.unwrap_or(1.0);
        let hi: Vec<Complex> = self.hi.iter().map(|w| w.scale(k_scale)).collect();
        let hi = &hi[..];
        let lo = &twiddle[..m];
        let logm = m.trailing_zeros();

        // Phase 1: strips of `c` values `r`; `y[k r_total + r]` gets the transform of length `m`.
        {
            let input = src.unwrap_or(&*x); // phase 1 only reads it; `x` is written in phase 2
            let cols = per(r / c);
            run_blocks(cols, column_blocks(y, r, cols), |r_first, mut rows| {
                let mut t1 = vec![Complex::default(); m * c];
                let mut t2 = vec![Complex::default(); m * c];
                for j in (0..rows[0].len()).step_by(c) {
                    let r0 = r_first + j;
                    for (mi, tile_row) in t1.chunks_exact_mut(c).enumerate() {
                        tile_row.copy_from_slice(&input[r * mi + r0..r * mi + r0 + c]);
                    }
                    self.plan_m.stockham_pow2(&mut t1, &mut t2, inverse, None, m, None);
                    for (row, tile_row) in rows.iter_mut().zip(t1.chunks_exact(c)) {
                        row[j..j + c].copy_from_slice(tile_row);
                    }
                }
            });
        }

        // Phase 2: strips of `c` values `k`; `x[k + q m]` gets the transform of length `r`.
        {
            let work = &*y;
            let cols = per(m / c);
            run_blocks(cols, column_blocks(x, m, cols), |k_first, mut rows| {
                let mut t1 = vec![Complex::default(); tile_len];
                let mut t2 = vec![Complex::default(); tile_len];
                let (t1, t2) = (&mut t1[..r * c], &mut t2[..r * c]);
                for j in (0..rows[0].len()).step_by(c) {
                    let k0 = k_first + j;
                    for b in 0..c {
                        let k = k0 + b;
                        let row = &work[k * r..(k + 1) * r];
                        for (ri, v) in row.iter().enumerate() {
                            let e = ri * k;
                            let w = hi[e >> logm] * lo[e & (m - 1)];
                            let w = if inverse { w.conj() } else { w };
                            t1[b + c * ri] = *v * w;
                        }
                    }
                    self.plan_r.stockham_pow2(t1, t2, inverse, None, r, None);
                    for (row, tile_row) in rows.iter_mut().zip(t1.chunks_exact(c)) {
                        row[j..j + c].copy_from_slice(tile_row);
                    }
                }
            });
        }
    }
}
