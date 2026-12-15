//! Two-phase transform on several threads (D46). `N = A B` is a matrix of `A` rows and `B`
//! columns; the transform is `B` transforms of length `A` over the columns, a multiplication by the
//! twiddle factors, and `A` transforms of length `B` over the rows. Each phase splits into rows that
//! do not depend on each other, so the threads work on disjoint chunks (`chunks_mut`) and no
//! `unsafe` is needed. The transposes make the columns contiguous.

use crate::{Complex, ComplexFft, Direction, Scale};
use std::thread;

/// The data of a threaded plan: the two row plans and the number of threads.
#[derive(Clone, Debug)]
pub(crate) struct TwoPhase {
    threads: usize,
    a: usize,
    b: usize,
    plan_a: ComplexFft,
    plan_b: ComplexFft,
}

/// Runs `f(first_row, chunk_of_a, chunk_of_b)` on chunks of whole rows of `a` and `b`, one chunk
/// per thread (the first on the calling thread). Both buffers hold `rows` rows of `row_len`.
fn for_rows<F>(threads: usize, row_len: usize, a: &mut [Complex], b: &mut [Complex], f: F)
where
    F: Fn(usize, &mut [Complex], &mut [Complex]) + Sync,
{
    let rows = a.len() / row_len;
    let per = rows.div_ceil(threads.clamp(1, rows));
    let f = &f;
    thread::scope(|s| {
        let mut jobs = a.chunks_mut(per * row_len).zip(b.chunks_mut(per * row_len)).enumerate();
        let first = jobs.next();
        for (i, (ca, cb)) in jobs {
            s.spawn(move || f(i * per, ca, cb));
        }
        if let Some((i, (ca, cb))) = first {
            f(i * per, ca, cb);
        }
    });
}

/// Like `for_rows` with one buffer.
fn for_rows1<F>(threads: usize, row_len: usize, a: &mut [Complex], f: F)
where
    F: Fn(usize, &mut [Complex]) + Sync,
{
    let rows = a.len() / row_len;
    let per = rows.div_ceil(threads.clamp(1, rows));
    let f = &f;
    thread::scope(|s| {
        let mut jobs = a.chunks_mut(per * row_len).enumerate();
        let first = jobs.next();
        for (i, ca) in jobs {
            s.spawn(move || f(i * per, ca));
        }
        if let Some((i, ca)) = first {
            f(i * per, ca);
        }
    });
}

/// Transposes `src` (`cols` rows of `rows` elements, `src[c * rows + r]`) into `dst` (`rows` rows of
/// `cols` elements), `m(r, c, v)` applied to each element; `dst` here is the chunk of rows
/// `first..` only. Blocks of columns keep the strided reads in the cache.
fn transpose<M>(src: &[Complex], rows: usize, cols: usize, first: usize, dst: &mut [Complex], m: M)
where
    M: Fn(usize, usize, Complex) -> Complex,
{
    const BLOCK: usize = 16;
    let count = dst.len() / cols;
    for c0 in (0..cols).step_by(BLOCK) {
        let c1 = (c0 + BLOCK).min(cols);
        for r in first..first + count {
            let out = &mut dst[(r - first) * cols..(r - first + 1) * cols];
            for c in c0..c1 {
                out[c] = m(r, c, src[c * rows + r]);
            }
        }
    }
}

impl TwoPhase {
    /// For a power of two `n` of at least 4: `A = 2^ceil(log2 n / 2)`, `B = n / A`. The row plans
    /// have the class and instruction set of `plan`.
    pub(crate) fn new(plan: &ComplexFft, threads: usize) -> Self {
        let n = plan.n;
        let a = 1usize << n.trailing_zeros().div_ceil(2);
        let b = n / a;
        let row = |len| ComplexFft::with_kernel_isa(len, plan.kernel, plan.isa).expect("row plan");
        TwoPhase { threads, a, b, plan_a: row(a), plan_b: row(b) }
    }

    pub(crate) fn threads(&self) -> usize {
        self.threads
    }

    /// Transform of `x` with `y` as work space; `twiddle` is the table of the whole plan
    /// (`exp(-2 pi i k / n)`) and `factor` the scale.
    pub(crate) fn run(&self, twiddle: &[Complex], x: &mut [Complex], y: &mut [Complex], dir: Direction, factor: Option<f64>) {
        let (a, b, t) = (self.a, self.b, self.threads);
        let inverse = dir == Direction::Inverse;
        let k = factor.unwrap_or(1.0);
        // 1. `x` is `A` rows of `B`; `y` gets `B` rows of `A`: the columns of `x`.
        {
            let src = &*x;
            for_rows1(t, a, y, |first, chunk| transpose(src, b, a, first, chunk, |_, _, v| v));
        }
        // 2. B transforms of length A, with the matching row of `x` as work space.
        for_rows(t, a, y, x, |_, ry, rx| {
            for (row, scratch) in ry.chunks_mut(a).zip(rx.chunks_mut(a)) {
                self.plan_a.process(row, scratch, dir, Scale::None).expect("row length");
            }
        });
        // 3. Twiddle factors `exp(-+2 pi i j k / n)` and the scale, `x` gets `A` rows of `B`.
        {
            let src = &*y;
            for_rows1(t, b, x, |first, chunk| {
                transpose(src, a, b, first, chunk, |k1, j2, v| {
                    let w = twiddle[j2 * k1];
                    let w = if inverse { w.conj() } else { w };
                    v * w.scale(k)
                })
            });
        }
        // 4. A transforms of length B, with the matching row of `y` as work space.
        for_rows(t, b, x, y, |_, rx, ry| {
            for (row, scratch) in rx.chunks_mut(b).zip(ry.chunks_mut(b)) {
                self.plan_b.process(row, scratch, dir, Scale::None).expect("row length");
            }
        });
        // 5. Bin `k1 + A k2` is at `x[k1 B + k2]`: transpose into `y`, then copy back.
        {
            let src = &*x;
            for_rows1(t, a, y, |first, chunk| transpose(src, b, a, first, chunk, |_, _, v| v));
        }
        let src = &*y;
        for_rows1(t, b, x, |first, chunk| chunk.copy_from_slice(&src[first * b..first * b + chunk.len()]));
    }
}
