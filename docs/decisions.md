Decisions
=========

Why `otfft-rs` is built the way it is. One entry per choice, newest at the end. A replaced entry
is marked superseded, not deleted.

D1: a port of the DEWETRON fork, read from the source
-----------------------------------------------------
*   **What:** `otfft-rs` ports the algorithms of OTFFT (OK Ojisan) as they are in the DEWETRON fork
    (<https://github.com/DEWETRON/otfft>), and uses its spec and benchmarks as the reference.
    Behaviour that differs is a decision here.
*   **Why:** the fork has tests, a spec and measured numbers for every area; a port can be checked
    against them.
*   **Rejected:** a binding to the C++ library (does not give a Rust-only build); a port from the
    original upstream only (no tests to compare with).

D2: C++ names and scales
------------------------
*   **What:** `fwd` divides by N and `inv` does not; `fwd0`, `fwdu`, `invu` and `invn` as in the
    C++ library. `process` takes `Direction` and `Scale` as arguments and the named methods are
    shortcuts.
*   **Why:** results can be compared with the C++ library and with its documentation without
    translating scales.
*   **Rejected:** RustFFT's convention (no scaling at all; the caller scales).

D3: immutable plan, scratch from the caller
-------------------------------------------
*   **What:** `ComplexFft` holds only the twiddle factors; `process(x, scratch, ...)` takes the
    scratch buffer. The plan is `Send + Sync`. `*_alloc` methods allocate a buffer per call.
*   **Why:** the C++ object owns a work buffer, so "one object per thread" is a rule the caller must
    remember (C++ FAC-6). In Rust the type system can allow sharing, and the caller can reuse one
    buffer for many calls.
*   **Rejected:** an internal buffer in a `RefCell` or a `Mutex` (not `Sync`, or a lock per call).
*   **Revisit when:** the threaded transforms (README step 7) need per-thread buffers inside a call.

D4: a private crate
-------------------
*   **What:** `publish = false`; no registry release. License MIT, with the notices of the original
    author and the fork kept.
*   **Why:** the project is private. The license of OTFFT (MIT) requires the notices to stay.

D5: scalar radix 2 first (stages replaced by D8)
------------------------------------------------
*   **What:** step 0 is a plain radix-2 Stockham with a twiddle table, power-of-two lengths only.
*   **Why:** a correct and tested baseline to measure the radix-4/8/16 and SIMD steps against, and a
    harness (direct-sum tests) that every later kernel must pass.
*   **Limit:** slow; not a replacement for the C++ library yet (CFFT-11).

D6: CI on three operating systems
---------------------------------
*   **What:** GitHub Actions runs `cargo test` and `cargo clippy --all-targets` on Linux, Windows and
    macOS with the stable toolchain; warnings are errors (`RUSTFLAGS=-D warnings`).
*   **Why:** the checks of AGENTS.md rule 10 run on every push and pull request, on every target
    the SIMD steps (README step 4) will have to support.
*   **Limit:** no benchmarks in CI; shared runners are too noisy for rule 9 measurements.

D7: benchmark against RustFFT with criterion
--------------------------------------------
*   **What:** `benches/complex_fft.rs` (criterion) times the complex forward transform of `otfft-rs`
    against RustFFT, in place with a caller-owned scratch buffer and no scaling, for N = 2^4 to
    2^20. `criterion`, `rustfft` and `realfft` are `[dev-dependencies]` only. Results go in
    `docs/benchmarks.md` with machine, compiler and command.
*   **Why:** RustFFT is the Rust reference for speed, and the numbers show which of README steps 3
    and 4 pays off first. Timing without allocation and scaling compares the transforms only.
*   **Rejected:** comparing only with the C++ library (needs it built on the same machine, and gives
    no Rust baseline); including scaling in the timing (RustFFT does not scale).
*   **Limit:** `realfft` is unused until the real FFT (README step 5). Short runs are noisy.

D8: radix-4 stages, with a radix-2 stage for odd log2(N) (stage order replaced by D9)
---------------------------------------------------------------------------------------
*   **What:** the transform runs radix-4 Stockham DIF stages (C++ class DIF4, written in scalar
    form) and ends with one radix-2 stage when log2(N) is odd. The twiddle table has N entries
    (it was N/2) because the radix-4 stage reads `exp(-2 pi i * 3p / n)`, up to index 3N/4. The
    radix-2 stage is no longer a general stage: it only runs with n = 2, where the twiddle is 1.
*   **Why:** README step 3, first kernel: half the passes over the data. Measured in B2: 15% to
    50% less time in absolute terms; not yet a clear gain over RustFFT below N = 2^20.
*   **Rejected:** a table of N/2 entries with a sign flip for indices above N/2 (a branch per
    twiddle for 4 KiB to 8 MiB saved); a runtime choice between radix 2 and 4 (no measured case
    where radix 2 wins; the per-length table of step 3 comes with radix 8 and 16).
*   **Limit:** the C++ `DIF4` is an AVX implementation; this is its scalar form, not a port of the
    SIMD code (step 4). Radix 8, 16 and DIT variants are separate commits.

D9: radix-8 stages in tiles, radix 4 or 2 to finish
----------------------------------------------------
*   **What:** the transform runs radix-8 Stockham DIF stages (C++ class DIF8, scalar form) while
    the current length is at least 8, then one radix-4 stage (length 4) or radix-2 stage (length
    2). The stage works on tiles of 8 butterflies: for each of the four pairs of streams `j` and
    `j + 4` it reads the tile, forms the sum and the twiddled difference, and only then does the
    two radix-4 butterflies and the stores. The radix-4 stage of D8 remains for the last stage (D10).
*   **Why:** README step 3, second kernel. Measured in B3: 23% to 54% less time than radix 4 at
    every length from 16 to 2^20.
*   **Rejected:** the direct radix-8 stage (v1: eight streams read in one step); it was no faster
    than radix 4 and up to 21% slower from N = 4096 (B3). Kept as a rule: a new kernel is
    measured against the previous one on the same machine in the same session before it is used.
*   **Limit:** the tile size 8 and the layout were not tuned; the twiddles are loaded for each
    butterfly instead of once per `p`. The C++ `DIF8` is an AVX implementation; this is its scalar
    form. Radix 16, DIT variants and the table of the fastest class per length are separate
    commits.

D10: the last radix-4 stage has no twiddles and no tiling
----------------------------------------------------------
*   **What:** with radix-8 stages first (D9), the radix-4 stage only runs as the last stage of a
    transform with log2(N) mod 3 = 2, where `n = 4`, `p = 0` and every twiddle factor is 1.
    `radix4_stage` is replaced by `radix4_last`, which does the four-point butterfly without the
    three multiplications. The radix-2 stage was already without twiddles.
*   **Why:** the multiplications were by 1. B4: 4% to 7% less time at N = 256, 2048, 16384 and
    131072; no change at 2^20.
*   **Rejected:** tiling this stage as in D9 (B4: no gain over the plain version, 2% to 4% slower at
    2^20). The general radix-4 stage with twiddles is not kept: nothing calls it.
*   **Limit:** the gain is small and close to the noise of the machine (1% to 4%); it was seen at
    four of four affected lengths below 2^20. If a radix-4 stage with twiddles is needed again (DIT
    kernels, or a table that picks radix 4 in the middle of a run), it comes back with that change.

D11: benchmark against FFTW through an optional feature and a small binding
---------------------------------------------------------------------------
*   **What:** `benches/vs_fftw.rs` times `otfft-rs`, RustFFT and FFTW 3 (`FFTW_MEASURE` and
    `FFTW_ESTIMATE`, planning limited to 10 s (superseded by D22), one thread) for N = 2^4 to 2^22, with the method of
    the C++ benchmark: one forward unnormalised transform with the plan built; `otfft-rs` works in
    place and includes the copy of the input, RustFFT and FFTW work out of place; random input in
    [-1, 1]; every result is compared with RustFFT first and a relative error above 1e-9 stops the
    run. FFTW comes from the system through a binding of six functions in
    `benches/support/fftw.rs`, behind the cargo feature `fftw` (off by default, `required-features`
    on the bench). `tests/fftw.rs` runs the binding (against the direct sum) and `otfft-rs` against
    FFTW.
*   **Why:** FFTW is the reference of the C++ benchmark and the common yardstick; the numbers can
    then be put next to those of `docs/benchmarks.md` of the fork, on the same machine only.
*   **Rejected:** the `fftw` crate (it brings `fftw-src` or a pkg-config build step and a
    dependency tree for a benchmark; the binding needs six functions); FFTW as a normal
    dev-dependency (CI and every contributor would need it); a pure-Rust FFTW lookalike (not FFTW).
*   **Limit:** one thread only (the C++ benchmark also has a 12-thread run with `fftw3_omp`);
    complex transforms only, and powers of two only; criterion statistics instead of the batches
    and medians of the C++ program; the planner lock serialises plan creation across threads
    (FFTW's planner is not thread-safe). The feature needs `libfftw3` on the linker path (on
    Linux `libfftw3-dev`); on other systems, set `RUSTFLAGS="-L <dir>"`. CI does not run it.

D12: the algorithm class is part of the plan
--------------------------------------------
*   **What:** `Kernel` names the algorithm class of a transform, with the names of the C++ classes
    (`Dif4`, `Dif8` now; `Dif16` and the `Dit` classes later). `ComplexFft::with_kernel(n, kernel)`
    makes a plan with a given class, `kernel()` returns it, and `ComplexFft::new(n)` uses
    `Kernel::default_for(n)`, which is `Dif8` for every length until the tuning of README step 8
    exists. `Dif4` has radix-4 stages (the general stage with twiddles is back, as D10 had removed
    it) and `Dif8` has the radix-8 stages of D9; both end with a smaller stage when log2(N) does
    not fit. Every class is tested against the direct sum.
*   **Why:** the fastest class is not a property of the algorithm. In the C++ benchmarks the best
    class per length differs between an Intel Core Ultra 7 (MSVC: DIF8 almost everywhere), a Ryzen
    9 9950X and a Ryzen 9 3900X (GCC: DIF4, DIF8, DIF16 or SixStep, by length), and the fixed table
    of the C++ fork loses 1.1x to 3.3x against the best (`docs/benchmarks.md` of the fork,
    "Algorithm selection baseline"; D22 there). A kernel that loses on one machine is therefore
    kept, as long as it is correct and tested, so that a per-machine table can choose it. This
    replaces the earlier practice of adding only kernels that were faster on the development
    machine (the Ryzen 3900X, one compiler).
*   **Rejected:** a cargo feature per class (a rebuild per machine, which D22 of the C++ library
    avoids); choosing by measuring at plan time (planning time and noise, left to step 8).
*   **Superseded in part** by D23: the default depends on the instruction set and the length.
*   **Limit:** the default is one class for all lengths, from B3 on one machine; there is no
    tuning file or `ffttune` port yet (README step 8). `Dif4` is not tiled (B2 is its measurement).
    Plans of different classes use the same twiddle table, `n` entries.

D13: the Dif16 class (radix-16 stages in tiles)
-----------------------------------------------
*   **What:** `Kernel::Dif16`: radix-16 Stockham DIF stages (C++ class DIF16, scalar form) in tiles
    of 8 butterflies, then one radix-8, radix-4 or radix-2 stage when log2(N) is not a multiple of
    4. A radix-16 butterfly is two radix-8 butterflies: on the sums `x[j] + x[j+8]` and on the
    differences times `exp(-+2 pi i j / 16)`. It is not the default (`Kernel::default_for` stays
    `Dif8`).
*   **Why:** D12: the best class differs between CPUs, so it is kept. Measured here (B6), it is the
    fastest class at N = 64 only, and 6% to 49% slower than `Dif8` at most lengths. A first version
    with the outputs of a tile written one stream at a time was slower again (13% to 129% more
    than `Dif8`, one pass) and is not kept; the guess that sixteen output streams thrash the cache
    sets was not supported by it.
*   **Rejected:** removing it because it loses on the Ryzen 3900X (D12). A guess, not tested: 16
    complex values are 32 doubles and x86-64 has 16 SSE registers, so the butterfly may spill to the
    stack, which would be different on ARM64 (32 floating-point registers).
*   **Limit:** one CPU measured; no ARM64 or Intel data yet. The code is long (the butterfly is
    written out with closures and arrays) and was not tuned further; N = 16, a single butterfly
    without memory traffic, takes 96 ns against 78 ns for `Dif8` with its extra radix-2 stage, so
    the cost is in the butterfly code and not in the cache.


D14: the Dit4 class (radix-4 decimation in time)
------------------------------------------------
*   **What:** `Kernel::Dit4`: Stockham DIT with radix-4 stages (C++ class DIT4), one radix-2 stage
    first when log2(N) is odd. Each stage is the transpose of the DIF stage with the same `n` and
    `s` (the DFT matrix is symmetric): inputs multiplied by the twiddle factors, then the 4-point
    DFT. The stages run in the reverse order, from `n = 2` or `4` up to `n = N`. The stage with
    `n = 4` has no twiddles and reuses `radix4_last`. Not the default.
*   **Why:** D12, every class stays. Measured (B7), it is 2% to 18% faster than `Dif4` and 1.2x to
    2.4x slower than `Dif8` on the Ryzen 3900X.
*   **Limit:** not tiled, so it is not comparable with the tiled `Dif8`; `Dit8` and `Dit16`
    (one per commit) come next. One CPU measured.


D15: the Dit8 class (radix-8 decimation in time)
------------------------------------------------
*   **What:** `Kernel::Dit8`: Stockham DIT with radix-8 stages (C++ class DIT8), one radix-2 or
    radix-4 stage first when log2(N) is not a multiple of 3. Each stage is the transpose of the
    `Dif8` stage with the same `n` and `s`: input `8p + r` is multiplied by `w^(rp)`, then the
    8-point DFT (two 4-point DFTs, as in `Dif8`) writes output `p + k n/8`. The stages run from
    `n = 2`, `4` or `8` up to `n = N`; the small first stages reuse the code of `Dit4`. Not the
    default.
*   **Why:** D12, every class stays. Measured (B8), it is faster than `Dit4` up to N = 2^14 and
    mixed above, and slower than `Dif8` at every length but N = 16.
*   **Limit:** not tiled, unlike `Dif8` (D9): the eight input streams of a DIT stage are `s`
    elements apart, and the stage reads them one butterfly at a time; the tiling of D9 may explain
    part of the gap above N = 2^15, but that is not measured. One CPU measured.


D16: the Dit16 class (radix-16 decimation in time)
--------------------------------------------------
*   **What:** `Kernel::Dit16`: Stockham DIT with radix-16 stages (C++ class DIT16), one radix-2,
    radix-4 or radix-8 stage first when log2(N) is not a multiple of 4. Each stage is the
    transpose of the `Dif16` stage with the same `n` and `s`: input `16p + r` is multiplied by
    `w^(rp)`, then the 16-point DFT (two 8-point DFTs, as in `Dif16`) writes output
    `p + k n/16`. The stages run from `n = 2`, `4`, `8` or `16` up to `n = N`; the small first
    stages reuse the code of `Dit4` and `Dit8`. Not the default.
*   **Why:** D12, every class stays. Measured (B9), it is faster than `Dif16` only at N = 16 to 64
    and slower or equal elsewhere, and it is not faster than `Dif8` at any length but N = 64.
*   **Limit:** not tiled, unlike `Dif16` (D13). This completes the classes of README step 3;
    the choice among them is step 8. One CPU measured.


D17: instruction sets (`Isa`) and the AVX2 stages of Dif4
---------------------------------------------------------
*   **What:** `Isa::{Scalar, Avx2}`, chosen per plan: `with_kernel_isa(n, kernel, isa)`, with
    `Isa::detect()` (`is_x86_feature_detected!("avx2")`) as the default of `new` and `with_kernel`.
    The AVX2 code is in `src/avx2.rs`, the only place with `unsafe`. A plan has `Isa::Avx2` only
    after the run-time check, so the call into the `target_feature` functions is sound; each
    function asserts its buffer lengths before it uses raw pointers (AGENTS rule 4). First
    kernel: the radix-4 stages of `Dif4` for a stride `s` of 2 or more (one `__m256d` is two
    `Complex`; the twiddle factor is the same for both) and the `n = 4` last stage. The first stage
    (`s = 1`) stays scalar.
*   **Why:** README step 4. The instruction set is a second axis next to the class (D12): the best
    class may differ per ISA, which is for step 8 to measure. No fused multiply-add and the same
    order of operations, so the result equals the scalar one bit for bit, which the tests check;
    FMA would be faster but would break that, and can come as its own decision.
*   **Measured (B10):** the AVX2 `Dif4` takes 0.51 to 0.94 of the scalar `Dif4` time and is faster
    than scalar `Dif8` from N = 4096 to 2^18.
*   **Limit:** only `Dif4` (and the radix-4 last stage of the other `Dif` classes); the other classes,
    SSE2, NEON and the `s = 1` stage are open. One CPU measured.


D18: the AVX2 stages of Dif8
----------------------------
*   **What:** `avx2::radix8_stage` for a stride `s` of 2 or more, with the same tiles as the scalar
    stage (D9), in pairs: the butterflies `t` and `t + 1` (`t` even) share `p` because `s` is even,
    so one `__m256d` holds both, and the twiddle factor of an output is the same for both. Same
    operations and order as the scalar stage, no FMA: the result equals the scalar one bit for bit
    (D17, tested). The first stage (`s = 1`) and the radix-2 stage stay scalar; the `n = 4` last
    stage is the AVX2 one of D17.
*   **Why:** README step 4; `Dif8` is the fastest scalar class (B6).
*   **Measured (B11):** the AVX2 `Dif8` takes 0.48 to 0.68 of the scalar `Dif8` time from N = 64 to
    2^18, and 0.83 at 2^20; it takes 0.50 to 0.77 of the AVX2 `Dif4` time from N = 16.
*   **Limit:** the other classes, SSE2 and NEON are open. One CPU measured.


D19: the AVX2 stages of Dif16
-----------------------------
*   **What:** `avx2::radix16_stage` for a stride `s` of 2 or more, with the tiles of the scalar stage
    (D13) in pairs of butterflies, as in D18. Same operations and order as the scalar stage, no
    FMA: the result equals the scalar one bit for bit (D17, tested). `Kernel::has_avx2` is now true
    for all three `Dif` classes. A trailing radix-8 or radix-4 stage of `Dif16` uses the AVX2
    stages of D18 and D17 (the radix-8 one since D18); the first stage (`s = 1`) and the radix-2
    stage stay scalar.
*   **Why:** README step 4, and D12: every class stays.
*   **Measured (B12):** 0.61 to 0.68 of the scalar `Dif16` time from N = 256 to 2^18, and 1.19x to
    1.52x the AVX2 `Dif8` time at every length. A guess, not tested: AVX2 has 16 `ymm` registers,
    fewer than the 16-point butterfly needs, so it spills (as in D13).
*   **Limit:** the `Dit` classes, SSE2 and NEON are open. One CPU measured.


D20: the first stage (s = 1) of Dif4 and Dif8 in AVX2
-----------------------------------------------------
*   **What:** with `s = 1` one `__m256d` holds the butterflies `p` and `p + 1`: each lane has its own
    twiddle factor, and `_mm256_permute2f128_pd` sorts the lanes into the outputs of `p` and of
    `p + 1`. `avx2::radix4_first` (from n = 8) and a branch of `avx2::radix8_stage` (from n = 16,
    so that there are two butterflies). Same operations as the scalar stage, no FMA: the result
    stays equal bit for bit (D17, tested).
*   **Why:** the C++ kernels vectorise this stage (`fwdcore<N,1>`); D17 and D18 had left it scalar.
*   **Measured (B13):** `Dif4` 0.22 to 0.47 of the earlier time up to N = 2^18; `Dif8` 0.66 to
    0.98 up to 2^18, and 1.05 to 1.08 from 2^19.
*   **Rejected:** a size limit that keeps the scalar stage for large `N` in `Dif8` (a threshold from
    one CPU; the choice per length is README step 8).
*   **Limit:** `Dif16` and the radix-2 stage keep a scalar first stage. `Kernel::default_for` is
    still `Dif8` (changed by D23), although B13 has `Dif4` faster at most lengths: the default changes only after
    a run that measures both together. One CPU measured.


D21: the last stage applies the scale
-------------------------------------
*   **What:** `process` hands the factor to the transform, and whichever stage is last (by class
    and length) multiplies its outputs by it, in the scalar and the AVX2 form. A stage that can
    be last has a `const SCALE: bool` parameter, so a stage that does not scale has no
    multiplication. The multiplication is applied to the finished outputs, as the separate pass
    did, so the results are the same bit for bit (tested for every class and `Isa`). The scalar
    stages with work arrays are `inline(never)`.
*   **Why:** README step 4: the separate pass was a scalar loop over all of the data.
*   **Measured (B14):** unitary transforms up to 27% faster; small for large `N`.
*   **Rejected:** scaling the inputs of the last stage, as the C++ kernels do (`scalepz2`): for
    1/sqrt(N) it rounds differently from the result so far. Inlined scalar stages: with two
    forms of each in the dispatch, N = 16 and 32 were up to 33% slower (measured with a
    harness outside the repository; that the size of the function was the reason is a guess that
    `inline(never)` supports).
*   **Limit:** `Dif4` at N = 32 is slower when scaled (B14). `Dif16` and the `Dit` classes are
    tested but not measured. One CPU measured.


D22: the FFTW benchmark follows the "fresh" mode of the C++ benchmark
--------------------------------------------------------------------
*   **What:** in `benches/vs_fftw.rs` every library gets its input copied before each run and the
    time includes the copy (C++ D37); FFTW plans without a time limit; `otfft-rs` is timed with
    `Dif4` and `Dif8`. Supersedes, in D11, the copy for the in-place library only and the limit of
    10 s.
*   **Why:** the C++ benchmark changed after D11, and numbers of two programs can only be compared
    if they time the same thing. With the limit FFTW's plan at 2^22 was about 4x slower (B15).
*   **Rejected:** the "resident" mode as well (a transform in place destroys its input, which
    criterion cannot refill outside the timing every few runs without a custom loop).
*   **Limit:** buffer alignment and statistics still differ (B15).


D23: the default class depends on the instruction set and the length
--------------------------------------------------------------------
*   **What:** `Kernel::default_for_isa(n, isa)`: `Dif4` for `Isa::Avx2` up to n = 2^19, `Dif8`
    otherwise. `default_for(n)` uses the instruction set of this CPU, and `ComplexFft::new` plans
    with both. Supersedes the single default `Dif8` of D12.
*   **Why:** B15, the run that measures both classes together as D20 asked: the AVX2 `Dif4` is
    faster than the AVX2 `Dif8` at every length from 16 to 2^19 (by 1.0x to 2.0x), about equal
    at 2^20 and slower at 2^21 and 2^22. With the default `Dif8` the transform took up to 4.0x the C++
    time; now it takes 0.84x to 2.19x. Scalar stages keep `Dif8`, the fastest scalar class (B6).
*   **Rejected:** a limit at 2^20 (equal there, 2%, within noise); a default that also looks at
    the length for scalar stages (nothing measured changed them).
*   **Limit:** one CPU (Ryzen 9 3900X), one run; lengths below 16 were not timed; `Dif16` and the
    `Dit` classes have no AVX2 stages that could change the choice, except `Dif16`, which B12
    puts behind `Dif8`. The per-machine choice is README step 8.


D24: FMA as its own instruction set (`Isa::Avx2Fma`)
-----------------------------------------------------
*   **What:** `Isa::Avx2Fma`, which needs AVX2 and FMA (`is_x86_feature_detected!` for both).
    `src/avx2.rs` writes the stages once and a macro compiles them twice, as `avx2::plain` (target
    feature `avx2`) and `avx2::fused` (`avx2,fma`); the two differ only in the complex
    multiplication, which is `_mm256_fmaddsub_pd` in the fused one (as the C++ `mulpz2`). A plan
    picks the module by its `Isa`. `Isa::Avx2` is as before and gives the scalar result bit for
    bit; `Isa::Avx2Fma` gives it up to rounding (the test checks 1e-13 of the largest value, and
    that it is not the bits of `Avx2`). `Isa::detect()` does not return it, so `new` is
    unchanged; `Kernel::default_for_isa` treats it like `Avx2` (D23).
*   **Why:** D17 left FMA as a decision of its own, and C++ D21 builds its AVX2 backend with it.
    As an instruction set of its own it costs nothing where it does not help, keeps the strict
    test and a reference that does not depend on FMA, and lets README step 8 choose it per
    machine. The benchmark `complex_fft` shows it next to `Avx2` for every class that has AVX2.
*   **Measured (B16):** a small gain on the Ryzen 9 3900X: `Dif4` takes 0.91 to 1.00 and `Dif8`
    0.93 to 1.01 of the time of `Avx2`, mostly within the noise of one run; accuracy the same
    within 2%.
*   **Rejected:** FMA in `Avx2` (loses the bit-for-bit equality for a gain of a few percent);
    `Avx2Fma` as the choice of `detect()` (the same reason; a CPU or a length where it pays can ask for it, README step 8);
    FMA in the butterflies' additions (there is no multiplication to fuse), or in the scale (it
    is applied to the finished outputs, D21).
*   **Limit:** one CPU measured. The two modules double the machine code of the AVX2 stages.


D25: the AVX2 stages of Dit4
----------------------------
*   **What:** `avx2::dit4_stage` for every stage with twiddles (`n` of 8 or more), in both forms
    of the instruction set (D24); the `n = 4` stage uses the AVX2 `radix4_last` (it was scalar).
    The inputs of a butterfly are multiplied by the twiddle factors, then the 4-point DFT of
    the `Dif` stages follows. With `s >= 2`, two neighbouring `q` share `p` and the twiddle
    factors, as in D17. With `s = 1`, which is the last stage, one vector holds the butterflies
    `p` and `p + 1`: the inputs `4p + j` and `4p + 4 + j` are sorted into one vector per `j`
    with `permute2f128`, each lane has its own twiddle factor, and the outputs are neighbours.
    Same operations and order as the scalar stage, no FMA in `Avx2`: the result equals the scalar
    one bit for bit (tested, D17). The radix-2 stage stays scalar.
*   **Why:** README step 4, and D12: every class stays.
*   **Measured (B17):** 0.14 to 0.72 of the scalar `Dit4` time, and 0.96 to 1.11 of the time of
    the AVX2 `Dif4`.
*   **Limit:** `Dit8` and `Dit16` are scalar so far, and so are their `n = 4` stages, which still
    call the scalar `radix4_last`. One CPU measured.


D26: the AVX2 stages of Dit8
----------------------------
*   **What:** `avx2::dit8_stage`, in both forms of the instruction set (D24), as `dit4_stage`
    (D25): the inputs are multiplied by the twiddle factors (all eight, as the scalar stage does,
    including the first, whose factor is 1), then the 8-point DFT of `Dif16` (`dft8`). With
    `s >= 2`, two neighbouring `q` share `p` and the twiddle factors. With `s = 1`, the last
    stage, one vector holds the butterflies `p` and `p + 1`, each lane with its own twiddle
    factors. A plan of 8 values is scalar (there is only one butterfly). The `n = 4` stage uses
    the AVX2 `radix4_last`. Same operations and order as the scalar stage, no FMA in `Avx2`: the
    result equals the scalar one bit for bit (tested, D17). The radix-2 stage stays scalar.
*   **Why:** README step 4, and D12: every class stays.
*   **Measured (B18):** 0.33 to 0.78 of the scalar `Dit8` time, 0.83 to 1.70 of the time of the AVX2
    `Dif8` and 0.91 to 2.74 of the time of the AVX2 `Dit4`.
*   **Not faster than `Dif8` or `Dit4`:** from N = 2048 the AVX2 `Dit8` is slower than both
    (B18). The stage is not tiled (D15); tiling it is a guess for the cause, not tested.
*   **Limit:** the multiplication by the first twiddle factor (1) could be dropped in the scalar
    and the AVX2 stage together, at the price of other signs of zero and of non-finite values;
    not done. `Dit16` is scalar so far, and so is its `n = 8` stage, which still calls the scalar
    `dit8_stage`. One CPU measured.


D27: the AVX2 stages of Dit16
-----------------------------
*   **What:** `avx2::dit16_stage`, in both forms of the instruction set (D24), as `dit8_stage`
    (D26): the inputs are multiplied by the twiddle factors (all sixteen), then the 16-point DFT
    of the `Dif16` stage, written as `dft16`: two 8-point DFTs, of the sums and of the
    differences times `exp(-+2 pi i j / 16)`. With `s >= 2`, two neighbouring `q` share `p` and
    the twiddle factors. With `s = 1`, the last stage, one vector holds the butterflies `p` and
    `p + 1`, each lane with its own twiddle factors. A plan of 16 values is scalar (one
    butterfly). The `n = 4` and `n = 8` stages of `Dit16` now use the AVX2 `radix4_last` and
    `dit8_stage` (they were scalar). Same operations and order as the scalar stage, no FMA in
    `Avx2`: the result equals the scalar one bit for bit (tested, D17). The radix-2 stage stays
    scalar. With this every class has AVX2 stages (`Kernel::has_avx2`).
*   **Why:** README step 4, and D12: every class stays.
*   **Measured (B19):** 0.40 to 1.00 of the scalar `Dit16` time, 0.53 to 1.51 of the time of the AVX2
    `Dif16` and 1.15 to 1.96 of the time of the AVX2 `Dit8`.
*   **Limit:** a 16-point butterfly holds 16 vectors of two values, as many as the 16 `ymm`
    registers of x86-64 with nothing left for the twiddle factors and constants, so it may spill
    to the stack (the guess of D13 for the scalar stage; the machine code was not checked). The
    stage is not tiled (D16). One CPU measured.


D28: SSE2 as an instruction set, `Dif4` first
---------------------------------------------
*   **What:** `Isa::Sse2` and the module `sse2`, one `Complex` in a `__m128d`, so a stage has no special
    case for the stride (`s = 1` needs no lane sorting as in D20). `Dif4` has `radix4_stage` (all
    strides) and `radix4_last` in SSE2 (`Kernel::has_sse2`); the other classes and stages run their
    scalar stages under `Isa::Sse2`. SSE2 has no `addsub`, so the complex multiplication takes
    the factor as `[w.re, w.re]` and `[-w.im, w.im]`: `re*wr + im*(-wi)` is `re*wr - im*wi` exactly,
    so the same operations in the same order give the scalar bits (tested, D17). `Isa::Sse2` is
    checked at run time like the others, although SSE2 is part of the x86-64 baseline.
*   **Why:** README step 6. One kernel per commit (AGENTS.md 2); `Dif4` first because it is the
    default with vector stages (D23).
*   **Not decided:** `Isa::detect()` still returns `Avx2` or `Scalar`, never `Sse2`, and
    `default_for_isa` has no rule for it. B20 says an SSE2 plan with `Dif4` beats the scalar default
    (`Dif8`) on the Ryzen 3900X, so `detect()` should return `Sse2` on a CPU without AVX2; to decide
    once more classes have SSE2 stages.
*   **Measured (B20):** 0.26 to 0.72 of the scalar `Dif4` time, 1.0 to 2.0 of the AVX2 `Dif4` time.
*   **Limit:** other classes, the radix-2 stage and NEON are open. One CPU measured.


D29: the SSE2 stage of Dif8
---------------------------
*   **What:** `sse2::radix8_stage`, the scalar stage with one `Complex` per vector: the same tiles of
    8 butterflies (D8, the streams share cache sets), the same operations in the same order, so
    the result equals the scalar bits (tested, D17), `Kernel::has_sse2` is true for `Dif8`. The
    stages of `Dif8` that are not radix 8 are those of `Dif4` (D28); the radix-2 stage stays scalar.
*   **Why:** README step 6, one kernel per commit.
*   **Measured (B21):** 0.63 to 0.91 of the scalar `Dif8` time, 0.93 to 1.61 of the SSE2 `Dif4` time. Still
    open: `detect()` and the default class with SSE2 (D28); on this CPU it would be `Dif4`.
*   **Limit:** the other classes and NEON are open. One CPU measured.


D30: the SSE2 stage of Dif16
----------------------------
*   **What:** `sse2::radix16_stage` (with `dft8`), the scalar stage with one `Complex` per vector: the
    same tiles of 8 butterflies (D8), the same operations in the same order, so the result equals
    the scalar bits (tested, D17). The multiplications by `exp(-+2 pi i j / 16)` use the same
    factor pair as the twiddle factors (D28). `Kernel::has_sse2` is true for `Dif16`. The other
    stages of `Dif16` are those of `Dif8` and `Dif4` (D28, D29).
*   **Why:** README step 6, one kernel per commit.
*   **Measured (B22):** 0.61 to 0.72 of the scalar `Dif16` time, 1.05 to 1.87 of the SSE2 `Dif4` time. `detect()` and
    the default class with SSE2 are still open (D28).
*   **Limit:** the `Dit` classes and NEON are open. One CPU measured.


D31: the SSE2 stage of Dit4
---------------------------
*   **What:** `sse2::dit4_stage`, the scalar stage with one `Complex` per vector: the inputs are
    multiplied by the twiddle factors, then the 4-point DFT follows, the same operations in the same
    order, so the result equals the scalar bits (tested, D17). It has no special case for `s = 1`
    (D28). `Kernel::has_sse2` is true for `Dit4`; its other stages are `radix4_last` (D28) and the
    scalar radix-2 stage.
*   **Why:** README step 6, one kernel per commit.
*   **Measured (B23):** 0.25 to 0.75 of the scalar `Dit4` time, 0.92 to 1.06 of the SSE2 `Dif4` time. `detect()` and
    the default class with SSE2 are still open (D28).
*   **Limit:** `Dit8`, `Dit16` and NEON are open. One CPU measured.


D32: the SSE2 stage of Dit8
---------------------------
*   **What:** `sse2::dit8_stage`, the scalar stage with one `Complex` per vector: the inputs are
    multiplied by the twiddle factors, then `dft8` (D30) follows, the same operations in the same
    order, so the result equals the scalar bits (tested, D17). No special case for `s = 1`
    (D28). `Kernel::has_sse2` is true for `Dit8`; its other stages are `radix4_last` (D28) and the
    scalar radix-2 stage.
*   **Why:** README step 6, one kernel per commit.
*   **Measured (B24):** 0.48 to 0.95 of the scalar `Dit8` time, 0.84 to 2.84 of the SSE2 `Dit4` time. `detect()` and
    the default class with SSE2 are still open (D28).
*   **Limit:** slower than `Dit4` by 2.1 to 2.8 at N=4096 and from 2^15 to 2^18 (B24), as the AVX2 form (D26); the stage is
    not tiled (untested guess). `Dit16` and NEON are open. One CPU measured.


D33: the SSE2 stage of Dit16
----------------------------
*   **What:** `sse2::dit16_stage` with `dft16`, the scalar stage with one `Complex` per vector: the
    inputs are multiplied by the twiddle factors, then the 16-point DFT follows (two 8-point DFTs, of
    the sums and of the differences times `exp(-+2 pi i j / 16)`), the same operations in the same
    order, so the result equals the scalar bits (tested, D17). No special case for `s = 1` (D28).
    `Kernel::has_sse2` is true for `Dit16`, so for every class; the radix-2 stage stays scalar.
*   **Why:** README step 6, one kernel per commit.
*   **Measured (B25):** 0.49 to 1.22 of the scalar `Dit16` time, 1.08 to 4.07 of the SSE2 `Dit4` time. `detect()` and the
    default class with SSE2 are still open (D28).
*   **Limit:** slower than the scalar `Dit16` at N=4096 and from 2^16 (1.06 to 1.22), and far behind `Dit4` from N=2048
    (B25); `Dit4` is the better class with SSE2 for `Dit`. Untested guesses: no tiling, register spills (D27). NEON is
    open. One CPU measured.


D34: NEON as an instruction set, `Dif4` first
---------------------------------------------
*   **What:** `Isa::Neon` and the module `neon` (AArch64 only), one `Complex` in a `float64x2_t`, as
    `sse2` (D28): no special case for the stride. `Dif4` has `radix4_stage` and `radix4_last`
    in NEON (`Kernel::has_neon`); the other classes and stages run their scalar stages under
    `Isa::Neon`. The complex multiplication takes the factor as `[w.re, w.re]` and
    `[-w.im, w.im]` and uses `vmulq_f64` and `vaddq_f64`, never `vfmaq_f64`, so the same
    operations in the same order give the scalar bits. `Isa::Neon` is checked at run time
    (`is_aarch64_feature_detected!`), although NEON is part of the AArch64 baseline. On other
    architectures it is not available. `detect()` does not choose it.
*   **Why:** README step 6 ("later NEON"), one kernel per commit (AGENTS.md 2), `Dif4` first as for SSE2.
*   **Not measured, not run here:** the development machine is x86-64 and has no emulator. The
    library is checked with `cargo clippy --lib` (with `-D warnings`) for `aarch64-apple-darwin` and
    `aarch64-linux-android`, but the NEON code ran only on the CI job `macos-latest` (Apple Silicon),
    which runs `every_isa_matches_the_direct_sum_and_the_scalar_bits` with `Isa::Neon`. No speed is
    claimed (AGENTS.md 9); `detect()` stays on `Scalar` for AArch64 until someone measures.
*   **Limit:** the other classes are open. No measurement.


D35: the NEON stage of Dif8
---------------------------
*   **What:** `neon::radix8_stage`, the scalar stage with one `Complex` per vector, as the SSE2 stage
    (D29): the same tiles of 8 butterflies (D8), the same operations in the same order (separate
    multiply and add, D34). `Kernel::has_neon` is true for `Dif8`; its other stages are those of
    `Dif4` (D34) and the scalar radix-2 stage.
*   **Why:** README step 6, one kernel per commit.
*   **Not measured, not run here:** as D34. Checked with `cargo clippy --lib` for two AArch64
    targets; run by the `macos-latest` CI job. No speed is claimed.
*   **Limit:** the other classes are open. No measurement.


D36: the NEON stage of Dif16
----------------------------
*   **What:** `neon::radix16_stage` (with `dft8`), the scalar stage with one `Complex` per vector, as the
    SSE2 stage (D30): the same tiles of 8 butterflies (D8), the same operations in the same order
    (separate multiply and add, D34). `Kernel::has_neon` is true for `Dif16`; its other stages
    are those of `Dif8` and `Dif4` (D34, D35).
*   **Why:** README step 6, one kernel per commit.
*   **Not measured, not run here:** as D34. Checked with `cargo clippy --lib` for two AArch64
    targets; run by the `macos-latest` CI job. No speed is claimed.
*   **Limit:** the `Dit` classes are open. No measurement.


D37: the NEON stage of Dit4
---------------------------
*   **What:** `neon::dit4_stage`, the scalar stage with one `Complex` per vector, as the SSE2 stage
    (D31): the inputs are multiplied by the twiddle factors, then the 4-point DFT follows, the same
    operations in the same order (separate multiply and add, D34). No special case for `s = 1`.
    `Kernel::has_neon` is true for `Dit4`; its other stages are `radix4_last` (D34) and the scalar
    radix-2 stage.
*   **Why:** README step 6, one kernel per commit.
*   **Not measured, not run here:** as D34. Checked with `cargo clippy --lib` for two AArch64
    targets; run by the `macos-latest` CI job. No speed is claimed.
*   **Limit:** `Dit8` and `Dit16` are open. No measurement.


D38: the NEON stage of Dit8
---------------------------
*   **What:** `neon::dit8_stage`, the scalar stage with one `Complex` per vector, as the SSE2 stage
    (D32): the inputs are multiplied by the twiddle factors, then `dft8` (D36) follows, the same
    operations in the same order (separate multiply and add, D34). No special case for `s = 1`.
    `Kernel::has_neon` is true for `Dit8`; its other stages are `radix4_last` (D34) and the scalar
    radix-2 stage.
*   **Why:** README step 6, one kernel per commit.
*   **Not measured, not run here:** as D34. Checked with `cargo clippy --lib` for two AArch64
    targets; run by the `macos-latest` CI job. No speed is claimed. The SSE2 form is slow at some
    lengths (D32); whether the NEON one is was not measured.
*   **Limit:** `Dit16` is open. No measurement.


D39: the NEON stage of Dit16
----------------------------
*   **What:** `neon::dit16_stage` with `dft16`, the scalar stage with one `Complex` per vector, as the
    SSE2 stage (D33): the inputs are multiplied by the twiddle factors, then the 16-point DFT
    follows, the same operations in the same order (separate multiply and add, D34). No special case
    for `s = 1`. `Kernel::has_neon` is true for `Dit16`, so for every class; the radix-2 stage stays
    scalar.
*   **Why:** README step 6, one kernel per commit.
*   **Not measured, not run here:** as D34. Checked with `cargo clippy --lib` for two AArch64
    targets; run by the `macos-latest` CI job. No speed is claimed. The SSE2 form is slower than the
    scalar one at some lengths (D33); whether the NEON one is was not measured. AArch64 has 32
    vector registers against 16 for SSE2, so the guess about register spills (D33) may not hold.
*   **Limit:** `detect()` does not choose `Neon`; that needs measurements on an ARM machine. No
    measurement.


D40: `detect()` chooses SSE2 when AVX2 is missing
-------------------------------------------------
*   **What:** `Isa::detect()` returns `Avx2` if the CPU has it, else `Sse2`, else `Scalar` (it was
    `Avx2` or `Scalar`, D17). `Avx2Fma` is still chosen only by asking for it (D24), and `Neon` is
    not chosen (D34). `Kernel::default_for_isa(n, Isa::Sse2)` follows the rule of AVX2 (D23): `Dif4`
    up to 2^19, `Dif8` above. The choice is a function of two flags (`Isa::choose`), so a unit test can
    cover the CPU without AVX2 on a machine that has AVX2.
*   **Why:** the SSE2 stages give the scalar bits (D28 to D33) and are faster than the scalar ones
    in the default class (B20 to B25): the SSE2 `Dif4` takes 0.43 to 0.95 of the time of the scalar
    `Dif8` (B26). A CPU without AVX2 got the scalar stages until now. On x86-64 `Scalar` is now chosen
    only if SSE2 is missing, which no x86-64 CPU does.
*   **Measured (B26):** `Dif4` is the fastest SSE2 class or within 6% of it at all lengths but N=32
    (`Dit8`, 0.82) and 2^20 (`Dif8`, 0.91); `Dit4` is as fast as `Dif4`. The `Dif8` rule for 2^20
    and above is that of AVX2. N=32 is not special-cased: one pass, a single short length.
*   **Limit:** the choice is measured on a CPU that also has AVX2, with `Isa::Sse2` asked for; no
    CPU without AVX2 was measured. Whether a CPU without AVX2 would choose another class is
    unknown. `detect()` for NEON is open (needs an ARM machine). The result is unchanged on a CPU
    with AVX2, and on AArch64 (`Scalar`).


D41: the real FFT is a complex FFT of half the length and a split
-----------------------------------------------------------------
*   **What:** `RealFft` (`src/real.rs`) runs a `ComplexFft` of length `N/2` on the pairs
    `x[2j] + i x[2j+1]` and splits the result: `X[k] = Xe[k] + w^k Xo[k]`, `X[N-k] = conj(X[k])`; the
    inverse builds `Z[k] = (X[k] + X[k+M]) + i (X[k] - X[k+M]) conj(w^k)` (`M = N/2`), runs the
    inverse complex transform and reads the real and imaginary parts as `y[2j]` and `y[2j+1]`. Both
    directions write and read the whole `N`-bin spectrum, as the C++ `RealFFT` (RFFT-1, RFFT-2): the
    names `fwd`, `fwd0`, `fwdu`, `inv`, `invu`, `invn` and the scales are those of the complex FFT
    (AGENTS.md 5). The scale is applied in the split step, the inner transform is unscaled. The
    inner transform uses the upper half of the spectrum buffer as its scratch buffer, so the caller
    gives no scratch buffer and nothing is allocated; the input of `inv` is destroyed.
    The twiddle table has `N/2 + 1` entries, the last one exactly `-1`.
*   **Why:** README step 5; the same algorithm as the C++ library (its `RealFFT` runs a complex FFT of
    length `N/2`, RFFT-6 of the C++ spec).
*   **Not decided / not done:** only power-of-two lengths from 2 (odd lengths come with the mixed
    radix and Bluestein steps, `planned.md`); a half-spectrum output (`N/2 + 1` bins); a SIMD split
    (the C++ library takes two values of `k` at once, its D66, D71; done in D42); the DCT-II, which is the next commit of step 5.
*   **Measured (B27):** 1.26x to 2.76x (forward) and 1.21x to 2.64x (inverse) the time of `realfft`, with the
    scalar split; the benchmark is `benches/real_fft.rs`.


D42: the split of the real FFT in AVX2
--------------------------------------
*   **What:** `avx2::real_split_fwd_pairs` and `avx2::real_split_inv` (both forms of the instruction
    set, D24): the split step of `RealFft` takes two bins at once. Forward: the bins `k` and `k + 1`
    and their mirrors `m - k`, `m - k - 1` (and the conjugates `n - k`, `m + k`, ...) for `k = 1, 3, ...`
    while the vectors at `k` and at `m - k - 1` do not overlap (`2k + 3 <= m`); the vector at
    `m - k - 1` is reversed (`permute2f128`), as the twiddle factors there. The scalar code does bin 0
    and the rest (the middle, at most a few bins). Inverse: bins `k` and `k + 1` below `m`, contiguous
    (from `n = 4`; `n = 2` stays scalar). The operations and their order are those of the scalar
    code, so `Isa::Avx2` gives the scalar bits (tested) and `Isa::Avx2Fma` differs by rounding as
    everywhere (D24). `RealFft::with_kernel_isa` and `isa()` give the tests a handle; the split follows the
    instruction set of the inner complex transform. SSE2 and NEON keep the scalar split: one value
    per vector would not do more than the scalar code.
*   **Why:** B27: the scalar split and the copy were about 40% of the time (a cross-run estimate); the
    C++ library does the same with two bins at once (its D66, D71).
*   **Measured (B28):** the forward transform takes 0.74 to 1.08 of its time in B27, the inverse 0.60 to 1.00; against
    `realfft` 1.05 to 3.01 (forward) and 0.90 to 2.12 (inverse).
*   **Limit:** still slower than `realfft` at every length for the forward transform, and at the shortest
    lengths and at 2^20 for both; not investigated. The copy of the input into the spectrum buffer
    is a separate pass (the C++ library skips it, its D45, D67). One CPU measured.


D43: the DCT-II through the real FFT of the same length
-------------------------------------------------------
*   **What:** `RealDct` (`src/dct.rs`) does what the C++ `DCT0` does: reorder (`y[p] = x[2p]`,
    `y[N-1-p] = x[2p+1]`), real FFT of length N, `X[k] = v[k].re Y[k].re + v[k].im Y[k].im` with
    `v[k] = exp(i pi k / (2N))` (the table is computed as there: `v[N-p]` from the swapped sine and
    cosine of `v[p]`); the inverse builds `Z[0] = X[0]`, `Z[k] = v[k] (X[k] - i X[N-k])`, runs the
    inverse real FFT and undoes the reordering. The scales and names are those of the C++ library
    (AGENTS.md 5; `fwdn` = `fwd`, `inv0` = `inv`), as `*_alloc` methods like the complex FFT; `process`
    takes the work buffers (`y`: N reals, `z`: N complex) from the caller. The scale is applied inside
    the real FFT (D41), so there is no extra pass. `N = 1` is the identity.
*   **Why:** README step 5; the same algorithm and the same formulas as the C++ library.
*   **Not done:** speed (no benchmark: no other crate in the dev-dependencies has a DCT; the cost is that
    of the real FFT of length N, D41, D42, plus two linear passes), a half-length real FFT (the DCT-II
    needs only `N` real values, and this runs a real FFT of N, as the C++ library), an orthonormal variant,
    other lengths. No speed is claimed.


D44: mixed radix with one generic scalar stage
----------------------------------------------
*   **Status:** the generic stage is replaced by butterflies per radix in D52 (the plan's radices, the table of
    twiddle factors and the order of the radices stay); `roots` is gone from the plan.
*   **What:** `ComplexFft::new(n)` accepts a length that is not a power of two and has only the prime
    factors 2, 3, 5 and 7. The plan holds the radices (largest first: 7, 5, 3, then 4, and a 2 if
    one factor 2 is left) and their roots of unity. One generic stage (`src/mixed.rs`) does the
    Stockham decimation-in-frequency step for any radix `r`: the `r` inputs `N/r` apart in the
    stride layout, the `r`-point DFT as `r^2` multiplications with the `r`-th roots, and the
    twiddle factor `exp(-+2 pi i p t / n)` from the plan's table (index `t p N / n`, as the power-of-two
    stages). The scale goes into the last stage (D21). Index arithmetic is `usize`, so the overflow of C++
    issue #16 cannot happen.
*   **API:** `kernel()` returns `Option<Kernel>` (it was `Kernel`): a mixed-radix plan has no class.
    `isa()` of such a plan is `Scalar`, because the stages are scalar. `with_kernel` and
    `with_kernel_isa` still take powers of two only; `RealFft` and `RealDct` too. `Error::UnsupportedLength`
    now means "not supported" (a prime factor above 7, or 0, or a non-power-of-two where only those work).
    The break of `kernel()` is internal to this private crate (AGENTS.md 5 concerns the names and scales
    of the C++ API, which are kept).
*   **Why:** README step 6; the C++ library runs any length with a mixed-radix algorithm (CFFT-5).
    One generic stage first (correctness for every combination, one place to check), the
    specialised butterflies and SIMD stages after it, one per commit as for the power of two.
*   **Not done:** radix-specific butterflies (3, 5, 7, 4, 2), SIMD stages, Bluestein for other prime
    factors (and the choice at which prime factor it beats the direct stage, C++ D13), a smooth
    padded length for it (C++ D42), the real FFT and the DCT for these lengths, tuning of the
    order of the radices. No speed is claimed and none was measured.


D45: Bluestein for any prime factor above 7, padded to a power of two
---------------------------------------------------------------------
*   **What:** (the padding to a power of two is superseded by D64) `ComplexFft::new(n)` runs Bluestein's algorithm (`src/bluestein.rs`) when `n` has a prime
    factor above 7. `X[k] = c[k] * sum over j of (x[j] c[j]) conj(c[k-j])`, with the chirp
    `c[j] = exp(-i pi j^2 / N)`; `j^2 mod 2N` is computed in `u64`, so the overflow of C++ issue #16
    cannot happen. The convolution is circular of length `L`, the next power of two of `2N - 1`, done
    by the power-of-two plan (forward, multiply by the kernel spectrum, inverse). The kernel spectrum
    (wrapped `conj(c)`, transformed with the scale `1/L`) is made once in `new`. The inverse is
    `conj(forward(conj(x)))`, so one kernel serves both directions. The scale factor of the call goes
    into the last multiplication by the chirp. The plan holds the data in a `Box`, `scratch_len()` is
    `2 L` (one buffer of `L` and the scratch of the inner transform), `kernel()` is `None` and `isa()`
    is that of the inner transform.
*   **Differs from C++:** the C++ library pads to a smooth length (2^a 3^b 5^c, its D42) and goes to
    Bluestein only above a prime factor of 100 (D13). Here the padding is a power of two, because the
    inner transform is then the fast, tested path, and the rule is "any prime factor above 7 means
    Bluestein for the whole length", because the generic stage costs `r^2` per butterfly and no
    break-even was measured.
*   **Why:** README step 6; every length has a plan.
*   **Not done:** a smooth padded length, the break-even against the generic stage (so a length such
    as 11 or 13 may be faster there), real FFT and DCT for these lengths, speed (no benchmark, no
    speed is claimed).


D46: threads with `std::thread::scope` and a two-phase transform
-----------------------------------------------------------------
*   **Status:** superseded in part by D48: the scheme (three transposes and a copy), the minimum length
    and the rule for one thread. The choice of `std::thread` instead of rayon, the safe chunking and
    the API stay.
*   **What:** `ComplexFft::with_threads(t)` (and `with_threads_from(t, min_len)`) gives a power-of-two
    plan a threaded run. `N = A B` with `A = 2^ceil(log2 N / 2)`: transpose, `B` transforms of length
    `A`, a transpose that multiplies by `exp(-+2 pi i j k / N)` and by the scale, `A` transforms of length
    `B`, a transpose, and a copy back (`src/threads.rs`). The two row plans have the class and
    instruction set of the plan. Each phase gives chunks of whole rows (`chunks_mut`) to the threads
    of one `std::thread::scope`, the first chunk on the calling thread, so the code is safe. The work
    space is the scratch buffer of the call (`x` and `y` serve as each other's scratch for the rows), so
    `scratch_len()` is unchanged. The default is one thread; the minimum length is `THREADS_MIN_LEN` = 2^20.
*   **Differs from the plan in the README:** it said `rayon` as an optional feature. AGENTS.md 3 keeps the
    library free of dependencies, so the threads are `std::thread`. It is a run-time setting of the plan,
    not a Cargo feature, because it costs nothing when unused. It also differs from C++ (OpenMP inside
    each stage, D17): the C++ library has a two-phase class as well (`TwoPhase`, its D35, D40), and
    this is that scheme with the rows as the unit of work.
*   **Threshold:** from B29, one pass on a 12-core machine: the cost of 5 scopes (thread starts, 250 µs
    to 1.3 ms) makes every thread count lose up to 2^18; at 2^19 two threads still lose; from 2^20 all
    win. One threshold for all thread counts and classes, as in the C++ choice of a compromise (its
    D17); `with_threads_from` lets the caller set another.
*   **Not done:** a thread pool (the starts are most of the cost: a persistent pool would move the
    break-even down, and needs shared state and probably `unsafe` or a dependency); threads for the
    real FFT, DCT, mixed radix and Bluestein; thresholds per class or CPU; the two-phase scheme on
    one thread (B31: slower than the plain plan at every length 2^14 to 2^23, so no use below the
    threads);
    NUMA and affinity. Measured on one machine only.


D47: tuning table as a value, and `ffttune` as a binary of the crate
-------------------------------------------------------------------
*   **What:** `Tuning` (`src/tuning.rs`) holds entries `(isa, log2 N) -> Kernel`, reads and writes the
    text format of the C++ tuning file (its D22, D23) for the serial table, with `isa` in place of the
    backend, and `ComplexFft::with_tuning(n, &Tuning)` plans with it. `ffttune`
    (`src/bin/ffttune.rs`) measures every class per length on one instruction set and writes the
    file, then reads it back with the library. The classes are checked against the result of `Dif4`
    (the C++ tool does the same) before they are timed.
*   **Differs from C++:** there the file is loaded into a global store under a mutex
    (`loadTuningFile`, `resetTuning`) and `selectAlgorithm` asks it first, so every plan changes. Here
    the table is a value that the caller passes, so a test or a thread cannot change another one's
    plans, there is no global state, and `ComplexFft::new` is unchanged. The cost: a program must
    call `with_tuning` itself. Also no `serial`/`threaded` column (the threaded plan has no table,
    D46), and the tool is built by `cargo build` (it has no dependency).
*   **Why:** README step 8. The best class differs between CPUs (README step 3, B30), and a file
    lets a machine use its own optimum without a rebuild (C++ D22).
*   **Rejected:** a global store (tests run in parallel and would depend on each other; AGENTS.md prefers
    safe, simple code); writing Rust source for the table (needs a rebuild, C++ D12); changing the
    built-in rule from this one run (it would need a measurement on more than one machine, as the C++
    D12 says, and a reviewed commit).
*   **Not done:** a check of the file against the CPU, compiler and thread count (the comments only
    record the CPU); a threaded table; tuning for the real FFT, DCT, mixed radix and Bluestein; a
    loader through an environment variable; a run-time calibration; a comparison of tuned against
    default plans (B30 gives the table, not that comparison).


D48: the fused two-phase transform
----------------------------------
*   **What:** the threaded transform of D46 is replaced by the scheme of the C++ `TwoPhase` class (its D35,
    D43), read in `otfft_algo_twophase.cpp` and `otfft_twophase.h`. `N = R M`. Phase 1 gathers a strip of
    `C` neighbouring columns of `x` (`x[R m + r]`) into a tile of `M C` values, runs the stages of the
    plan on it as `C` interleaved transforms of length `M`, and stores the rows into `y[k R + r]`.
    Phase 2 gathers `C` rows of `y`, multiplies them by `W_N^(r k)` and the scale, runs `C` interleaved
    transforms of length `R`, and stores `C`-value pieces into `x[k + q M]`. Each phase passes over the
    data once (D46's scheme did five passes) and the tiles stay in the cache. The shape `(M, C)` is the
    table of the C++ library for 2^16 to 2^24 (tiles of at most 2^13 values), with `C = 16` at 2^21 and 2^22
    for one thread as in its D56, and `M` the larger half with `C` at most 4 for shorter lengths.
*   **Code:** the stage drivers `stockham_dit4/8/16` and the DIF loop take a `top`: `top = N` is the
    plain transform; a tile is a plan of length `M C` run with `top = M`, so the stage functions see
    `n * s` equal to the plan's length, as always. Twiddle factors: `W_N^e = hi[e >> log2 M] * lo[e & (M - 1)]`
    from two small tables (the plan's first `M` entries and `R` entries of the plan), as the C++ code;
    a table of `N` entries read at `r k` was slow (a throwaway run of the first version, one thread, 2^22:
    290 ms for a forward plus an inverse transform against 206 ms with the two small tables, one pass). The threads write disjoint column blocks of the rows of `y` and `x` (`chunks_mut` per row and
    a block per thread), so no `unsafe`. Each thread allocates its two tiles per call.
*   **Thresholds:** B32 (lengths up to 2^22; longer ones are untested for speed): two or more threads win from 2^19, one thread from 2^20 to 2^22
    (`ComplexFft::THREADS_MIN_LEN`, `SERIAL_TWO_PHASE_LEN`); the one-thread two-phase transform loses at
    2^19 and below and at 2^23 and above (with this code). One threshold for all classes and thread counts
    (the C++ D17 compromise); `with_threads_from` takes another.
*   **Differs from C++:** no non-temporal stores (they need `unsafe` and an alignment check; AGENTS.md 4),
    no `FourStep` for one thread at 2^23 and 2^24, the shapes were not swept here (the C++ table was taken as
    it is, apart from the strip width for shorter lengths), the tiles are allocated per call, the thread
    starts are those of `std::thread::scope` (no pool), and `ComplexFft::new` does not choose it (the C++ table
    does from 2^20 on one thread: D43); the caller asks with `with_threads`.
*   **Not done:** non-temporal stores; a thread pool; `FourStep`; a sweep of `M` and `C`; a measurement of
    the effect of the physical page layout (C++ D53); the real FFT, DCT, mixed radix and Bluestein on
    threads; `ComplexFft::new` choosing two-phase at 2^20 to 2^22; other CPUs and thread counts than B32.


D49: straight-line transforms for the lengths 2 to 16, and a scalar split up to 32
----------------------------------------------------------------------------------
*   **What:** `src/small.rs` has the transform of 2, 4, 8 and 16 values as straight-line code: the 2- and
    4-point butterflies, 8 as two 4-point transforms and a combining step, 16 as 4 x 4 with its twiddle factors
    between the two rounds; forward and inverse (`const INV`) and the scale. A plan from `ComplexFft::new` for these
    lengths (`straight`) calls it in place of the stages; it needs no scratch buffer (the length of
    `process`'s scratch is unchanged and still checked), no copy back and no dispatch on class or instruction
    set. `with_kernel` and `with_kernel_isa` keep the stages, so the tests of every class and instruction set
    still reach the stage code. The real FFT of N <= 32 does the forward split as one scalar loop
    (`SPLIT_SCALAR_MAX`), and the scalar split no longer computes `(m - k) % m`.
*   **Why:** B33: a plan of 4 values took 22 ns against 6 ns for RustFFT, mostly fixed cost (perf: 97 cycles,
    360 instructions for 16 flops of work; the copy back after an odd number of stages is one of them), and
    the real FFT of 8 spent half its time in the scalar split.
*   **Rejected:** straight-line 32 and 64 by recursion over arrays (100 and 355 ns, slower than the stages); a
    split with AVX2 pairs for N = 32 (the call costs more than it saves, B33); an in-place last stage to
    avoid the copy back (the kernels take separate source and destination slices; it would need in-place
    variants in four instruction sets, so not here).
*   **C++:** not compared; the C++ decisions D66 and D67 (read as decisions, not as code) work on the split and
    the copy of the input of the real FFT, which are not ported here.
*   **Not done:** SIMD codelets (RustFFT's are, at 2 to 5 ns for 2 to 4 values); 32 and 64; the real FFT's
    fixed cost; reading the input directly in the real FFT's first stage (C++ D45, D67); the scalar radix-2
    stage of odd `log2 N`.


D50: `ComplexFft::new` uses the one-thread two-phase transform from 2^20 to 2^22
-------------------------------------------------------------------------------
*   **What:** `ComplexFft::new(n)` returns `with_kernel_isa(...)` followed by `with_threads(1)`: a power of two from
    2^20 to 2^22 gets the two-phase transform of D48 on one thread, every other length the plain plan. The real FFT
    and the DCT plan their inner transform with `new`, so they get it from N = 2^21 (inner 2^20). Plans made with a
    class (`with_kernel`, `with_kernel_isa`, `with_tuning`) stay plain, so a caller who wants one gets it.
*   **Why:** B32 (1.17x, 1.33x, 1.27x at 2^20 to 2^22) and B34 (the real FFT 0.69 to 0.84 of its time). The C++ library
    does the same in its default table (its D43). Supersedes the item "`ComplexFft::new` choosing two-phase" of the
    Not done list of D48.
*   **Limit:** one CPU (Ryzen 9 3900X, AVX2); B32 was one pass; the physical page layout (C++ D53) was not varied;
    `Isa::Sse2` and the scalar plans were not measured with it (the tiles use the plan's own class and instruction set,
    so they work, and the tests of D48 cover every class). The results differ from the plain plan by rounding only. A
    caller who wants the plain plan uses `with_threads(0)`. A tuning file still decides the class of a plan made with
    `with_tuning`, not whether it is two-phase.
*   **Not done:** a measurement on another CPU or with SSE2; a tuning-file entry for it; the real FFT at 2^20 (inner
    2^19, outside the range; the plain complex transform is slower there than two-phase at one thread, B32).


D51: measured: mixed radix and Bluestein against RustFFT (no code change)
-------------------------------------------------------------------------
*   **What:** `benches/other_lengths.rs` and B35. The two claims "not benchmarked" of D44 and D45 are replaced by the
    numbers: mixed radix 8x to 16x the time of RustFFT; Bluestein 1.2x to 1.8x from N = 101 and 8x to 15x for N = 11,
    13 and 22.
*   **Consequence for the open items:** the largest gap of the other lengths is the mixed-radix stage (generic scalar,
    `r^2` per butterfly), so radix-specific butterflies and SIMD (README step 6, next) come before any change to
    Bluestein; for a prime factor below about 100 a direct radix (11, 13, ...) or a smooth padded length
    (C++ D13, D42) would be the candidate for the short primes. Neither was tried; the break-even is not measured.


D52: butterflies per radix for the mixed-radix stages
-----------------------------------------------------
*   **What:** `src/mixed.rs` has one stage function per radix 2, 3, 4, 5 and 7 (`stage_r`, a const generic over the radix
    and the direction) instead of the generic stage of D44. The butterfly of 2 is a sum and a difference; of 4 it is
    the one of `small.rs` (D49); of 3, 5 and 7 it is `dft_odd`: with `s_j = a_j + a_(r-j)` and `d_j = a_j - a_(r-j)`
    the outputs `X[m]` and `X[r-m]` are `a_0 + sum of cos(2 pi j m / r) s_j` plus and minus `-i` times `sum of
    sin(2 pi j m / r) d_j`, which is `(r - 1)^2` real multiplications against `4 r^2`. The twiddle factors of a
    butterfly (`exp(-+2 pi i p t / n)`) are read once per `p`, not once per value, and the multiplication is skipped
    for `p = 0` and `t = 0`. The roots of unity table of the plan is no longer needed.
*   **Why:** B35: the mixed radix took 8x to 16x the time of RustFFT, with the generic stage as the cause (r^2 complex
    multiplications, a modulo and a twiddle read per value). B36: 0.16 to 0.48 of the time after, 2.1x to 5.3x RustFFT.
*   **Rejected:** a Winograd or Rader algorithm for 5 and 7 (fewer multiplications, more additions and more code;
    the symmetric form is short and gets most of the gain); radix 8 or 16 for the powers of two inside a mixed length
    (the radix-4 and -2 stages stay; the plan's radix choice is unchanged).
*   **Not done:** SIMD stages (AVX2 passes for 3, 5 and 7 as in the C++ library's D28, D64), a different order of the
    radices, fusing a radix 2 or 4 stage with a prime one, the smooth padding of Bluestein. Measured on one CPU.


D53: the real FFT and the DCT-II for every even length
------------------------------------------------------
*   **What:** `RealFft::new(n)` accepts every even `n` of at least 2, and `RealDct::new(n)` accepts 1 and every even `n`.
    The inner transform is `ComplexFft::new(n / 2)`, which is a power-of-two, mixed-radix or Bluestein plan; the
    split steps are the same code for any `m = n / 2`: the scalar loops did not depend on a power of two, the AVX2
    forward pairs need `n` even and the AVX2 inverse pairs `m` even (the call site falls back to the scalar loop for an odd
    `m`; the assertions of the two functions now say so instead of "power of two"). A Bluestein half plan needs a scratch
    buffer larger than the `n / 2` values of the upper half of `y`, so `RealFft` allocates one for that call
    (`half_transform`); the other plans use the upper half as before. `with_kernel_isa` still needs a power of two.
    `RealDct` is unchanged apart from the guard: its reorder and its weights work for any even `N`.
*   **Why:** README step 6 (the real FFT and the DCT for the other lengths); what the C++ library supports for the real
    FFT was not read for this decision.
*   **Rejected:** odd lengths (a real FFT of odd `N` has no half-length complex transform; they would need a
    full complex transform of the real input or a different algorithm); a stored scratch buffer in the plan for the
    Bluestein case (the plans are immutable and can be shared between threads, README design notes; allocation per call is a cost only there).
*   **Limit:** B37: 1.5x to 5.0x the time of `realfft` (5.0x at N = 24; the mixed-radix half is 2.1x to 5.3x RustFFT, B36);
    the Bluestein case allocates on each call; the AVX2 split is used only when the half plan has `Isa::Avx2` (a mixed-radix half was
    scalar, so its split is too); one CPU. No threads for these plans.
*   **Not done:** odd lengths; SIMD for the mixed-radix half (README step 6); the scratch buffer without allocation.


D54: AVX2 stages for the mixed radix
------------------------------------
*   **Decision:** a mixed-radix plan has `Isa::Avx2` on a CPU with AVX2 (`Isa::Scalar` otherwise, also with only SSE2 or
    on ARM), and `mixed::stage` then calls `avx2::plain::mixed_stage::<R, SCALE>` when `s >= 2`. One `__m256d` holds the
    values `q` and `q + 1` of a butterfly (the inputs `q + s * (p + j * m)` are adjacent in `q`); the butterfly is the
    scalar one of D52 on registers, with the same operations in the same order, and the twiddle factor of `p` is
    broadcast. The last `q` of an odd `s` and the whole first stage (`s = 1`) use the scalar butterfly. The stage is
    compiled with `avx2` only, without fused multiply-add, so its result equals the scalar stage bit for bit; the
    `fused` copy that the macro makes is unused (`dead_code` allowed). `with_kernel_isa` is still for powers of two.
*   **Why:** README step 6 (the C++ library has AVX passes for the radices 3, 5, 7, its D28, D64; not read here). Bit
    equality keeps the results of an AVX2 CPU and of any other the same, as for the power-of-two classes (D17).
*   **Rejected:** fused multiply-add for mixed plans (it would give other bits than the scalar stage and `detect()`
    never picks `Avx2Fma`); vectorising the first stage over `p` (the twiddle factors differ per lane and the outputs
    interleave, so it needs gathers or transposes; not tried).
*   **Limit:** B38: 0.15 to 0.92 of the time of B36; the stage with `s = 1` (and every stage of lengths like 7, where `s`
    is 1 for one stage only) stays scalar; the real FFT with a mixed half uses the AVX2 split since the half plan has
    `Isa::Avx2`; one CPU; forward only.
*   **Not done:** SSE2 and NEON stages for mixed radix (D65); the first stage in SIMD.


D55: the first mixed-radix stage in AVX2
----------------------------------------
*   **Decision:** the stage with `s = 1` also has an AVX2 form, `avx2::plain::mixed_first::<R, SCALE>`. Two values `p`, `p + 1`
    per register (the inputs `p + j * m` are adjacent in `p`); the twiddle factors differ per lane, so the multiplication takes
    a real and an imaginary vector built from the two factors, and the two results go to `R * p + t` and `R * (p + 1) + t`
    with two 128-bit stores (no transpose). `p = 0` (no twiddle factor, so the bits stay those of the scalar stage) and the last
    `p` of an odd `m` use the scalar butterfly. Same operations as D54, so it equals the scalar stage bit for bit.
*   **Why:** D54 left it scalar, and D54 had the idea of gathers or transposes; the lanes need neither. **Supersedes** the
    rejected item "vectorising the first stage over `p`" of D54.
*   **Limit:** B39: 0.67 to 0.99 of the time of B38; one CPU; forward only.
*   **Not done:** SSE2 and NEON stages for mixed radix (D65).


D56: the forward real FFT reads its input in the first stage of the half transform
---------------------------------------------------------------------------------
*   **Decision:** `RealFft::process_fwd` no longer copies the pairs of `x` into `y` before the complex transform of length
    `n / 2`. `ComplexFft::process_from` (crate-private) takes the source as a separate read-only slice: the first stage of the
    Stockham drivers (all six classes and the mixed radix) reads it instead of `x`, and phase 1 of the two-phase transform
    gathers its tiles from it; Bluestein, the straight-line lengths and `n < 4` copy first. `x: &[f64]` is viewed as
    `&[Complex]` with `unsafe` (`Complex` is `repr(C)`, two `f64`, alignment 8; the comment at the cast states it).
*   **Why:** B40: the copy pass was 6% to 10% of the forward time; the data layout already was the one of the complex values.
*   **Tests:** `process_from_equals_process_on_a_copy` (`src/lib.rs`, bit equal to `process` on a copy, the output buffer
    holds NaN so a read of it fails, all classes and instruction sets, mixed, Bluestein, straight, two-phase), and the real
    FFT tests against the direct sum (`tests/real.rs`, `tests/real_other.rs`, `tests/threads.rs`).
*   **Limit:** B40: 0.88 to 0.94 of the earlier time, 1.1x to 2.5x the time of `realfft` (1.1x to 1.2x from 2^12 to 2^18, 1.7x
    to 1.9x from 2^20: the complex transform of length 2^19 and above is the cost); one CPU; forward only.
*   **Not done:** the same for the inverse (the last stage writing to `y`: the destination changes with the parity of the
    stage count); the split step into the last stage; the cache cliff of the complex transform at 2^19 (B31, B40).


D57: the one-thread two-phase transform from 2^19, with the tile 512 by 8
-------------------------------------------------------------------------
*   **Decision:** `ComplexFft::SERIAL_TWO_PHASE_LEN` is `2^19..=2^22` (it was `2^20..=2^22`), and the shape of 2^19 on one
    thread is `M = 2^9`, `C = 8` (the shape of 2^19 with two or more threads stays `M = 2^10`, `C = 4`, D48). `ComplexFft::new`
    therefore plans 2^19 as two-phase on one thread, and so does the real FFT of 2^20 (inner 2^19).
*   **Why:** B41. A grid of shapes at 2^19 (one thread, best of 7, `M` from 2^8 to 2^11, `C` from 4 to 32) put `M = 2^8` or `2^9`
    with `C = 8` at 4.9 to 5.0 ms, `M = 2^10` with `C = 4` (the old shape) at 6.6 ms and the plain plan at 5.8 ms. The same grid
    at 2^20 to 2^22 found nothing clearly better than the table of D48/D50 (differences within the noise of 5%, one batch each).
    Supersedes the item "the real FFT at 2^20" of the Not done list of D50.
*   **Why not more:** the plain plan takes 5.1x as long at 2^19 as at 2^18 (the two buffers of 16 MB no longer fit the 16 MB of
    L3 of a core complex), and the two-phase plan is 1.9x the plain plan at 2^18 (about 2.2 ms against 1.1 ms); even at its best it does not remove the
    jump. RustFFT takes 3.6 ms at 2^19 on this machine (B41).
*   **Limit:** one CPU; one pass of the grid; `Isa::Sse2` and the scalar plans were not measured here.
*   **Not done:** a cheaper two-phase transform (the copies and the twiddle product of phase 2 are the extra cost); radix-8 or
    radix-16 stages that are as fast as radix 4 in the cache (`Dif8` is 1.7x `Dif4` at 2^18, so fewer passes do not pay).


D58: register transforms of 16 and 32 with AVX2
-----------------------------------------------
*   **Decision:** a plan from `ComplexFft::new` with `Isa::Avx2` (or `Avx2Fma`) for the length 16 or 32 runs
    `avx2::small_dft::<N, N / 4, N / 8, SCALE>` in place of the scalar straight-line transform of 16 (D49) and of the stages
    of 32. The vector is two `Complex`; the transform is four rows of `M = N / 4`: the 4-point DFTs down the columns (all
    vector operations, two columns per vector), the twiddle factors, the 128-bit halves of two rows exchanged so that a lane
    holds a row, then a DFT of length `M` over the vectors with no shuffle at all (the lanes are two independent signals:
    `dft4` for 16, one radix-2 step and two `dft4` for 32) whose outputs are `X[k1 + 4 k2]`, adjacent in memory. The loops
    are unrolled by a macro (`unroll!`, the optimiser did not unroll them: B43 notes), the rows of a pair are computed
    twice from the input (the second pair needs the input, so the outputs of the first are kept in registers), and
    `process_from` and the real FFT use it like any other plan. `with_kernel` and `with_kernel_isa` still run the stages.
*   **Why:** B43 (against the C++ library and RustFFT on the same machine): 16 takes 13.7 ns (was 23.5) and 32 takes
    30.6 ns (was 92), the C++ library 14.2 and 29.2 ns, RustFFT 13.8 and 27.1 ns. Part of the cost of the stages at these
    lengths is that every stage reads and writes memory and builds its twiddle factors with scalar loads; this keeps all
    the values in registers.
*   **Tried, not kept:** the same design for 64 and 128 (rows of 16 and 32): 93 to 97 ns and 430 to 500 ns against 109 and
    250 ns for the stages (B43: C++ 56 and 126 ns); it needs 32 or 64 vectors alive, there are 16 registers, and the
    values go through the stack (a memset of the arrays and about 400 vector moves in the disassembly at 64). A recursive
    scalar straight-line 32 and 64 was also slower than the stages (D49).
*   **Limit:** one CPU; AVX2 only (SSE2, scalar and NEON plans keep the old paths); the rounding differs from the stages (the
    tests compare with the direct sum and with the stages up to `1e-12`); not measured with `Avx2Fma` (`detect` does not
    choose it).
*   **Not done:** 8 (13.6 ns against 10.6 for C++), 64 and 128 (1.9x the C++ time), 256 (1.3x); the twiddle factors of the
    stages (`twiddle_pair`: built by scalar loads and a shuffle per use, which a table in the plan would avoid).


D59: radix 8 and the power of two first in the mixed-radix plan
---------------------------------------------------------------
*   **Decision:** `mixed::radices` puts the power of two first, as 8s and then a 4 (two 4s when the exponent is 1 modulo 3 and at least 4) or a 2, and the odd primes after it (7, 5, 3). Radix 8 is a butterfly of the AVX2 stage and of the scalar one with the
    arithmetic of `small::dft8` (two 4-point DFTs and the factors `W16^2`, `-i`, `W16^6` for the odd one), so the AVX2 stage still
    equals the scalar one bit for bit. The butterfly loops of the odd radices are unrolled by macro (`unroll_h!`, 1 to 3).
*   **Why:** profiling at 480 and 1000 (perf): with the odd radices first the stride `s` of the next stage was odd (5, 15, 25,
    125 ...), and each of those stages ran one scalar butterfly per `p` for the last `q` of the odd stride, which took about a
    fifth of the points and the larger part of the time; with the power of two first every stride is even and no stage has a
    tail. Radix 8 saves a stage (480: 4 stages instead of 5) and makes the number of stages even more often (the copy of the
    result from the scratch buffer to `x` after an odd number of stages was 5% of the time).
*   **Tried, not kept:** FMA in the butterflies of the odd radices (`Isa::Avx2Fma` for mixed plans): 1.5% to 4% fewer cycles
    at 480, 1000 and 10080, with other bits than the scalar stage; not worth giving up the equality. Reordering alone (4s first) was 10% slower at 480 (the first stage of radix 4 is slow, 3.4 cycles per point) and 8% faster at 1000.
*   **Limit:** B45: 0.85x to 0.99x of the earlier time, 1.5x to 1.7x the best of the three other libraries; the first stage
    costs 3.4 to 4 cycles per point against 2.4 for the others; a length without a factor 2 (odd lengths) still has odd strides and
    the scalar tail; 10^6 is memory bound (16 MB buffers). One CPU.
*   **Not done:** a two-phase transform for the mixed radix (the C++ library, RustFFT and FFTW are at 10 ms for 10^6, otfft-rs at
    17 ms); fewer stages for the odd radices (15 as one butterfly); a first stage that costs as much as the others.


D60: two-phase transform for a length that is not a power of two (C++ D40, D61)
-------------------------------------------------------------------------------
*   **Decision:** (the range and the choice of `M` are superseded by D62) a mixed-radix plan (AVX2) of length `N` from 2^19 + 1 to 6,000,000 runs as a two-phase transform on one thread
    (`src/two_mixed.rs`, `ComplexFft::MIXED_TWO_PHASE_LEN`). `N = R M` with `M` the largest divisor up to `sqrt(N)` (at least 32,
    `R <= 16 M`, `N >= 1024`: the rules of the C++ `TwoPhaseMixed`, read in `src/otfft_algo_twophasemixed.cpp` of the DEWETRON
    repository). Phase 1: strips of 4 neighbouring `r` are gathered into 4 rows of a tile, each row is transformed with the plain plan
    of length `M`, and stored into `y[k R + r]`. Phase 2: strips of 4 neighbouring `k`, `y[k R + r]` times `W_N^(r k)` (and the scale)
    into the rows of the tile, each row transformed with the plan of length `R`, stored into `x[k + q M]`. The twiddle is the product of
    two small tables (`W_N^i`, `i < M`, and `W_N^(q M)`, `q < R`; the exponent `r k` is tracked as `q M + rem`, one carry per step because
    `k < M`). The sub-plans are the plans `ComplexFft::new(M)` and `new(R)` (mixed radix, D59, or a power of two), so the stage code is
    not duplicated. `with_threads(t)` with any `t >= 1` gives the same one-thread plan for these lengths, `with_threads(0)` the plain one.
*   **Why:** the plain plan at 10^6 runs every stage through 16 MB buffers and was 1.7x the best of the other libraries (B45). The
    tile of 4 rows stays in the cache, so the data goes through memory twice, not once per stage.
*   **Differences from the C++ library:** the range is not that of its D61 (2^19 < N <= 2,500,000): A/B on this CPU (B46) has the
    two-phase plan faster from 518,400 (0.90x) to 5,000,000 (0.82x) and 6,000,000 (0.83x), slower below 480,000 and at 8,000,000. No
    threads (the C++ library has them from 250,000 with at least 4, D40, and non-temporal stores, D62); the tile rows are copied with
    scalar loops, not vector ones.
*   **Limit:** AVX2 plans only (SSE2, scalar and NEON mixed plans stay plain); the result differs from the plain plan by rounding only;
    one CPU; the range edges were measured at a few lengths and depend on how `N` splits (a length with only small divisors can give an
    uneven `M`, `R`).
*   **Not done:** threads for the mixed lengths; strips of other widths than 4 (not tried); vector gather and scatter of the tiles; the
    split for lengths with a prime factor above 7 (Bluestein).


D61: phase 2 of the mixed two-phase transform in AVX2, and the order of the phase-1 gather
-----------------------------------------------------------------------------------------
*   **Decision:** `avx2::twiddle_row` computes the row of phase 2, `y[r] * hi[q] * lo[rem]` with `r k = q m + rem`, two values per
    vector: the two table entries are loaded as 128-bit halves, multiplied, and multiplied with `y` (the same operations in the same
    order as the scalar code, no fma, so the result equals it bit for bit). The inverse transform uses conjugated tables (`lo_inv`
    in the plan, `hi` conjugated per call) instead of conjugating the product, which is the same value. The phase-1 gather reads
    the `w` neighbouring values of the input together (`mi` outer, `b` inner), so each cache line of the input is read once per strip.
*   **Why:** a profile of 10^6 after D60 (B46) had 56% of the time in the glue of `TwoPhaseMixed::run` and 41% in the stages.
    After this change `run` is 37% and `twiddle_row` 14% (perf, 200 calls).
*   **Tried, not kept (A/B on 10^6 and 5,000,000, B47):** the same order change for the phase-1 store into `y` and for the phase-2
    scatter into `x` (reading the tile with a stride of a row): 10^6 got slower (15.2 ms against 13.7 ms before the change; each of the
    two alone: 14.2 ms); a strip of 8 instead of 4: 12.4 ms against 11.55 ms at 10^6 (faster at 2,000,000: 29.2 against 30.5 ms).
*   **Limit:** AVX2 only (other plans keep the scalar loop); the remaining copies of `run` (gather, store and scatter of 16-byte values
    with a stride) are memory bound and not vectorized; one thread.
*   **Not done:** a blocked transpose for the stores (instead of the strided scatter); non-temporal stores for the phase-1 rows (C++ D62:
    with several threads only); a strip width by length (8 from about 2,000,000).


D62: split of the mixed two-phase transform without a 4 KiB stride; range to 16,000,000
---------------------------------------------------------------------------------------
*   **Decision:** `two_mixed::split` takes the largest divisor `M` up to `sqrt(N)` (at least 32, `R <= 16 M`) such that neither `M` nor
    `R` is a multiple of 256, and gives no split (the plain plan) where there is none (3 * 2^20). `MIXED_TWO_PHASE_LEN` is 2^19 + 1 to
    16,000,000 (it was 6,000,000, D60). The lower edge stays.
*   **Why:** the A/B of D60 had the two-phase plan slower at 6,400,000 and 8,000,000 and faster at 6, 7 and 9 million. Timing every split of
    N (B48) shows the split decides: 6,400,000 takes 175 ms as 2500 x 2560, 107 ms as 1600 x 4000 and 116 ms as 2000 x 3200; 8,000,000
    takes 225 ms as 2560 x 3125 and 134 ms as 2000 x 4000. The slow splits have a factor that is a multiple of 256 values: a row of 4096 bytes
    or a multiple of it, so the strided reads and writes of a strip (phase 1 reads and phase 2 writes `x` with a stride of `M`, the stores into
    `y` and the reads of `y` use a stride of `R`) fall on few sets of the L1 cache. This is a hypothesis that fits the data (2048 x 3125 has `M` = 8 x 256 and took 205 ms), not a measurement of cache misses; the
    worst split at 6,400,000 (256 ms) was not looked at.
*   **Result (B48):** with the rule 6,400,000 takes 117 ms (was 178) and 8,000,000 152 ms (was 221); the two-phase plan is faster than the plain
    one at 12, 14.4, 16, 20 and 30 million (0.84x to 0.95x), equal at 25 million.
*   **Not kept:** a lower edge: with the vector phase 2 (D61) the two-phase plan is still slower from 100,000 to 480,000 (1.2x to 1.8x) and equal at
    504,000, so the real FFT of 10^6 (half transform of 500,000) stays on the plain plan.
*   **Limit:** one CPU (L1 of 32 KB, 8 ways); the rule is a guess about the cause and keeps the largest divisor next to the root, which is not always
    the fastest split (800 x 2500 took 27.7 ms at 2,000,000 against 30.4 ms for 1250 x 1600); not measured for the split of every length.
*   **Not done:** padding the rows of `y` instead of avoiding the factor (needs a larger work buffer); a choice of the split by the time of the
    sub-plans.


D63: first mixed stage and mixed stages with a constant direction
-----------------------------------------------------------------
*   **Decision:** `avx2::mixed_first` and `avx2::mixed_stage` are wrappers that call `mixed_first_dir` and `mixed_stage_dir` with the
    direction as a const generic (`INV`), so the sign masks and blends of `mul_j`, `dft4` and the twiddle conjugation are constants in the
    loops. In the first stage the twiddle factors of `p` and `p + 1` are loaded as two 128-bit halves of one vector (`_mm256_set_m128d`) and
    split into the doubled real and imaginary parts (`movedup`, `permute`), not built from four scalar loads; the loads are pointer reads
    with a bound that follows from the loop (`(R - 1)(m - 1) step < twiddle.len()`), not bounds-checked indexing. The arithmetic is
    unchanged, so the AVX2 stage still equals the scalar one bit for bit.
*   **Why:** a profile of 480 (perf annotate) showed the first stage at 43% of the time with the sign handling of `inverse`
    (`vpsllq`, `vpbroadcastq`, `vblendvpd`), the four-load twiddle build and about 600 scalar integer instructions around 200
    vector ones.
*   **Result (B49):** 480 1.24 to 0.95 µs, 1000 2.80 to 2.41, 3000 10.26 to 9.05, 10080 35.4 to 30.9, 100000 491 to 446, 10^6 11.62 to 10.96 ms
    (complex); the first stage is 36%, 29% and 24% of the time at 480, 1000 and 10080 (was 43%, 39%, 31%). The mixed stages with `s >= 2`
    gain from the constant direction too (the 7% of the first change was measured on all stages together, 480: 1.25 to 1.16 µs).
*   **Tried, not kept:** one 256-bit store for two adjacent outputs `t`, `t + 1` of a `p` (`permute2f128`) for the even radices: within the
    3% noise (480: 1.03 to 1.06 µs, 100000: 460 to 448 µs).
*   **Limit:** AVX2 only; the code of the stages is twice as large (two directions); instructions per cycle are about 3.4 at 1000 (perf stat),
    so the rest of the gap is the number of instructions, not stalls.
*   **Not done:** a first stage with a table of twiddle vectors in the plan (no index arithmetic); fusing the first two stages (8 x 5 as one
    pass); radix 8 for the stages with `s >= 2` where the radices are 4 or 2 (fewer passes); SSE2 and NEON stages.


D64: smooth padded length for Bluestein
---------------------------------------
*   **Decision:** `bluestein::padded_len(n)` chooses the length `L >= 2 n - 1` of the convolution: the power of two, or a length with the
    prime factors 2, 3, 5 and 7 (planned as mixed radix, D44) where its estimate is smaller. The estimate is `L` times 1 for a power of two, 1.15 for a
    mixed-radix plan, and 1.15 x 1.2 where the power of two in `L` is below 2^3 or above 2^10; the smallest estimate wins. The inner plan is
    `ComplexFft::new(L)`, so `scratch_len()` is `2 L` as before. D45 chose the power of two only; this replaces that choice (the rest of D45 stays).
*   **Why:** for 10007 the power of two is 32768 (1.6 x 20013) and a mixed plan of 20160 is faster (B50); for 140009 the inner transform of
    282240 takes a third of the time of 524288. The two factors of the estimate and the range of the power of two are from timing every smooth
    candidate near the minimum for 140009, 100003 and 50021 (B50): the smallest smooth length can be much slower than the best
    (100003: 200704 = 2^12 x 49 took 3.6 ms against 2.4 ms for 201600 and 3.1 ms for the power of two), and lengths with 2^11 or more and with
    a power of two below 8 were the slow ones (the strides of D62 are probably part of the cause, not measured).
*   **Result (B50):** 0.32x to 0.9x of the time with the power of two where the rule picks a smooth length (3001: 0.75, 4099: 0.62, 10007: 0.67, 70001: 0.52,
    140009: 0.32, 300007: 0.47); the same where it keeps the power of two (1009, 8009, 16001, 30011: 1.00 to 1.04, noise). Primes in the four-way benchmark:
    10007 238 to 166 µs, 100003 2.9 to 2.18 ms; 1009 unchanged.
*   **Limit:** one CPU, AVX2; the factors 1.15 and 1.2 and the range 2^3 to 2^10 were fitted to 20 lengths and are not checked on another machine; the best
    candidate can still be 10% to 20% faster than the one chosen (the model does not see the radices); `new` for a Bluestein length searches up to
    `L / 1.15` numbers for a smooth one (at most about 10^6 steps for a length of 10^6: about a millisecond).
*   **Not done:** choosing the candidate by the time of a trial transform in `new`; Rader's algorithm for the primes (a transform of length `p - 1`
    that is smooth, no padding); a better model of the stages (radices, strides); real FFT sizes through Bluestein were not measured.


D65: SSE2 and NEON stages for the mixed radix, one butterfly source
-------------------------------------------------------------------
*   **Decision:** the butterflies of the mixed-radix stage (`dft4`, `dft8`, the odd radices 3, 5, 7, and `stage_r`) are written once in
    `mixed.rs` over a trait `Cx` (add, subtract, multiply, scale by a real, multiplication by -i, load, store). `Complex` implements it (the
    scalar stage, same operations as before), and so do `sse2::Cx2` (one `Complex` in a `__m128d`) and `neon::Cx2` (a `float64x2_t`).
    `sse2::mixed_stage::<R, SCALE>` and `neon::mixed_stage::<R, SCALE>` are the entry points, with the target feature, and `mixed::stage`
    calls them for `Isa::Sse2` and `Isa::Neon`. The multiplication is that of `sse2::mul` (D28): `re * w.re + im * (-w.im)`, which is
    `re * w.re - im * w.im` exactly, and no fused multiply-add, so the bits are those of the scalar stage. A plan from `new` has `Isa::Avx2` on a CPU with
    AVX2, else `Isa::Sse2` (it was `Scalar`), else `Scalar`; `Neon` is not chosen (D34). New: `ComplexFft::with_isa(n, isa)` makes a plan of a
    power of two or a smooth length with the set asked for (tests and benchmarks need it, since `new` chooses); `Avx2Fma` is refused for a mixed length.
*   **Why:** README step 6, the open item of D54 and D55. One source keeps the three forms equal by construction, and the test checks the bits.
*   **Result (B51):** with `Isa::Sse2` the transform takes 0.83x to 0.9x of the time of `Scalar` from 48 to 10^5, 0.6x at 6, 1.00x at 10^6 (the memory-bound two-phase size, which is
    AVX2 only). The gain is small; the reason was not profiled (a guess: the scalar code already uses `xmm` registers and SSE2 instructions). AVX2 is 0.34x to 0.44x of the scalar time.
*   **Tried, not kept:** the twiddle factor of `p` kept as the pair `(wr, wi)` outside the loop over `q`, instead of split inside `mul`: no gain (0.84 to 0.96, within the noise of the other form).
*   **Limit:** measured with `Isa::Sse2` asked for on a CPU that has AVX2 (as D40); no CPU without AVX2 was measured. The NEON form compiles for two AArch64 targets
    (`cargo clippy --lib --target aarch64-apple-darwin`) and its bit-equality test runs only on AArch64 (CI); no speed is claimed for NEON, so `new` does not choose it. A mixed plan with
    `Sse2` has no two-phase form (AVX2 only, D60).
*   **Not done:** NEON on an ARM machine (measurement, then `detect()`); SSE2 for the two-phase transform; the first stage over two values (needs `p` and `p + 1` in one register, so AVX2 only).


D66: egui/eframe for the benchmark app
--------------------------------------
*   **Decision:** the benchmark app (`docs/spec/benchui.md`) is built with `egui`/`eframe`, with `egui_plot` for the charts. The dependency lives in the app crate only; the library stays free of dependencies (AGENTS.md rule 3).
*   **Why:** one Rust binary for Windows, Linux and macOS, so one installer recipe per system and no second language; charts are available. Considered: `iced` (fewer chart widgets), `slint` (separate UI language, licence choice), Tauri (a JS toolchain and a WebView per OS), a native toolkit per system (three code bases).
*   **Limit:** the look is not native. Not measured: start-up time or binary size.


D67: FFTW is never shipped, only found or downloaded by the user's app
----------------------------------------------------------------------
*   **Decision:** no installer, release page or mirror of ours contains `libfftw3`. The app loads it at run time (UI-7) from the system, from a file the user chooses, or (Windows x86-64 only) from a copy that the app downloads from fftw.org on the user's request, checked against a pinned SHA-256 (UI-23). On other systems it shows the package-manager command and does not run it.
*   **Why:** FFTW is GPL; shipping it would make the installed bundle GPL, while this crate is MIT and private (D4). The user fetching it themselves distributes nothing from us. Same run-time loading as D11, which avoids the link-time dependency.
*   **Limit:** the fftw.org URL, version and hash were not checked; the official Windows build is old and may lack newer SIMD paths, so its speed may understate FFTW on that machine (the report must say the version). Not decided: whether a GPL notice in the window is enough.


D68: profiles are sent by e-mail
--------------------------------
*   **Superseded by D100** (the repository is public; profiles go to a GitHub issue).
*   **Decision:** the app saves the profile file and opens a `mailto:` link with a prefilled subject (CPU, system, version); the user attaches the file. The app uploads nothing and the body carries no profile data (UI-12, UI-11).
*   **Why:** no hosting, account or privacy duty for us; the repository is private now, so an issue page is not open to outside users. Considered: an issue in this repository (needs access), a server or form (hosting, privacy). When the repository becomes public an issue page can be added without changing the format.
*   **Limit:** `mailto:` cannot attach files, so the user does one manual step; a system without a mail program uses the copy buttons. Mail size limits for large profiles were not checked (the Profile preset writes many samples: the file size is not measured yet).


D69: the first release is unsigned
----------------------------------
*   **Decision:** the Windows and macOS builds of the benchmark app are not code-signed or notarised in version 1 (UI-17). The release notes explain how to start them; SHA-256 sums are published.
*   **Why:** no certificates exist yet. Waiting for them would block the profiles we want.
*   **Limit:** users see SmartScreen and Gatekeeper warnings, and some may stop there; macOS on recent versions makes this harder than Windows. Not measured: how many give up. Revisit when a certificate is bought.


D70: platforms of the benchmark app, version 1
----------------------------------------------
*   **Decision:** Windows x86-64, Linux x86-64, Linux AArch64, and macOS universal (x86-64 and AArch64). Windows ARM64 is not built in version 1; the C++ artefact list (UI-20) and the FFTW help (UI-23) follow the same list.
*   **Why:** Linux AArch64 and Apple Silicon give the NEON data that D65 lacks, on hosted runners at low cost; Windows ARM64 adds a runner and an installer for few users.
*   **Limit:** an x64 build of the app under emulation on Windows ARM64 works but is marked as emulated in the profile (UI-9). Not checked: that the hosted ARM Linux runner is available to a private repository.


D71: AVX-512 flags are recorded now, kernels come later
-------------------------------------------------------
*   **Decision:** the profile records the AVX-512 subsets the CPU reports (UI-9) although no kernel uses them. AVX-512 kernels are planned for the library later (`planned.md`, PLN-8); when `Isa` gets such a variant the app times it through `Isa::is_available` (UI-4) and the profile format stays version 1 (unknown keys are ignored, UI-10).
*   **Why:** profiles collected now show which CPUs have AVX-512 and which subsets, before a kernel is designed; no measuring group for a kernel that does not exist.
*   **Limit:** the flags say nothing about speed; AVX-512 can lower the clock on some CPUs, which only a measurement of a real kernel shows.


D72: C++ OTFFT through the artefacts of its releases
----------------------------------------------------
*   **Decision:** the app compares with the C++ OTFFT by loading the shared library `otfft_c` of a release of the DEWETRON repository at run time, chosen from its `manifest.json` and checked by SHA-256 (UI-20 to UI-22). Option A of the two considered; no C++ is built here. Option B (a shim built against static libraries and linked in) is not used.
*   **Why:** the C++ project now ships exactly this: a C ABI (ABI 1), shared libraries, a manifest with hashes, the backend and the thread count per plan. The app then needs no C++ compiler and the C++ version can change without a new app.
*   **Limit:** read, not run. `rc2` has no Linux AArch64 and no macOS x86-64 library (#112), needs OpenMP runtimes on Windows and Linux, and is a pre-release. The loader (UI-22) and the real-transform comparison (both n-bin spectra) are not built.


D73: workspace with bench-core and bench-app beside the library
---------------------------------------------------------------
*   **Decision:** the root `Cargo.toml` keeps the `otfft-rs` package and gains `[workspace] members = ["bench-core", "bench-app"]`. `bench-core` (measuring, machine summary, profile file; dependencies `otfft-rs`, `rustfft`, `serde`, `serde_json` with `float_roundtrip`) and `bench-app` (binary `otfft-bench`; the `egui` window of D66 comes in a later step) are `publish = false` (D4). `cargo test` at the root tests only the library; CI runs `--workspace`.
*   **Why:** UI-18, AGENTS.md rule 3: the library has no dependencies, and the app's dependencies (`serde`, later `egui`) stay out of the library's build and `Cargo.lock` for the library user. The first step is the command line and the profile because the profile is what we need from other CPUs, and the window can wait.
*   **Limit:** `Cargo.lock` is shared by the workspace, so it changes with the app's dependencies; `benches/four_way.rs` and `bench-core/src/measure.rs` hold the same method twice until the shared crate of UI-18 exists. `serde_json` needs `float_roundtrip` for a profile to read back bit-equal.


D74: egui 0.38 and egui_plot 0.39 for the window, drawn by one function
-----------------------------------------------------------------------
*   **Decision:** the window of the benchmark app is `eframe`/`egui` 0.38 with `egui_plot` 0.39 (D66 chose the toolkit; these are the versions that fit each other, one `egui` in `Cargo.lock`). `App::show(&mut Ui)` draws everything and holds the state; `eframe::App::ui` only calls it, so the tests run frames with `egui::Context::run_ui` and no window system. The measuring runs on its own thread and reports through a channel; the window never blocks. Saving goes through a review window first (UI-11); a path is a text field, there is no file dialog (no dependency for it yet).
*   **Why:** UI-1, UI-11, UI-19. A drawn frame in a test catches panics in each state (idle, running, results, review) and the state changes can be asserted.
*   **Limit:** a test frame shows nothing of the look; the window was looked at once on Windows. No file dialog: the user edits the path. Cancel is looked at between lengths. The `eframe` default features pull in many crates (graphics, windowing, accessibility); binary size and start-up time were not measured.


D75: the Standard preset, and how a profile tells `new` from a class
--------------------------------------------------------------------
*   **Decision:** a preset is a list of jobs (kind and length). Each job gives, in the profile, one otfft-rs row made with `ComplexFft::new` or `RealFft::new` (`class: null`: what a caller gets), at powers of two with a preset that times classes one row per `Kernel` on `Isa::detect()` (`class: "Dif8"` and so on, UI-4), and one row of RustFFT (complex) or `realfft` (real). The Standard preset is complex and real at 2^4 to 2^22, nine smooth lengths and six primes (complex), seven other even lengths (real); the lengths are those of `benches/other_lengths.rs` and `four_way`, without the prime 1000003, which takes long. `realfft` joins the app's dependencies for the real kind.
*   **Why:** UI-2 and UI-4; a maintainer rebuilding a tuning table (UI-13) needs the time of every class next to what `new` chose, and the profile format needs no new key.
*   **Limit:** one instruction set (the detected one); no threads; the lengths are a sample, not a sweep. The run time of Standard is in `docs/benchmarks.md` only if measured there; none is claimed here. A real length that is not a power of two has no class rows because `RealFft::with_kernel_isa` needs one.


D76: the measuring thread pins itself and raises its priority; the noisy rule trims the extremes
------------------------------------------------------------------------------------------------
*   **Decision:** `bench-core/src/sched.rs`: for the length of a run the measuring thread pins itself to the logical CPU it is on (Windows: `SetThreadAffinityMask`; Linux: `sched_setaffinity`) and raises its own priority (Windows: `THREAD_PRIORITY_HIGHEST`; macOS: the user-interactive QoS class; Linux: not, it needs a privilege), and undoes both when the guard is dropped. On by default; the window has a check box and the command line `--no-pin`. The profile records `pin_and_raise`, `pinned_cpu` and `priority_raised` in `settings` (keys that an older reader ignores and a newer reader defaults). A measurement is noisy when the 7 samples without the smallest and the largest differ by more than 10% of the median; before, all 7 had to be within 10%.
*   **Why:** on a hybrid CPU the scheduler moves the thread between core types, and 181 of 348 rows of the Standard run were noisy (B52); pinned and raised, 4 to 33 were. UI-5 said the app does not change the priority; it now says that only the measuring thread is changed and only for the run. One outlier no longer makes a row noisy; the samples that are left must agree.
*   **Result (B52):** one Windows machine: noisy rows of 348, pinned and raised 33 and 4, not pinned 44, 85 and 107. The background load was not controlled.
*   **Limit:** which core the thread is pinned to is whatever the scheduler had chosen: on a hybrid CPU it can be an efficiency core, and the profile does not say which kind. The Linux and macOS paths compile and are tested in CI only (Linux) or not at all (macOS); the effect there was not measured. A thread that is pinned to a busy core waits if something else needs it. The system calls are declared by hand (`unsafe extern`, SAFETY comments) to keep the crate free of a `libc` dependency; the invariants are in `sched.rs`.
*   **Not done:** choosing a performance core on purpose (needs the topology per system); reading the power plan or the governor; offering to repeat noisy rows.


D77: how the installers are made
--------------------------------
*   **Superseded in part by D96:** the Windows installer is an MSI made with WiX, no longer an Inno Setup `.exe`.
*   **Decision:** one workflow, `.github/workflows/release.yml`, builds on `windows-latest`, `ubuntu-latest`, `ubuntu-24.04-arm` and `macos-latest`, from a version tag (a pre-release with `SHA256SUMS`) or, without releasing, on a pull request that touches `packaging/`, the app or the workflow. Windows: an Inno Setup `.exe` (per user, no administrator rights, `PrivilegesRequired=lowest`) and a portable `.zip`. Linux: an AppImage (built with `appimagetool`, run unpacked in CI because the runner has no FUSE) and a `.tar.gz`. macOS: `lipo` of the two `apple-darwin` builds into one `.app` in a `.dmg` made with `hdiutil`; the app is unsigned (D69). The licence texts of the dependencies come from `cargo about` (`packaging/about.toml`, `about.hbs`) into `THIRD-PARTY-LICENSES.txt` in every package. Each package is installed or opened and run on its runner (UI-15). The profile address (UI-12) comes from the repository variable `PROFILE_ADDRESS` at build time.
*   **Why:** UI-14 asks for an installer per system without administrator rights and the licence texts. Inno Setup is on the Windows runners and builds a per-user installer with a short script; WiX would give an `.msi` with more work and no gain for per-user use. An AppImage needs no root and no packaging for each distribution. A universal `.dmg` serves Intel and Apple Silicon with one file.
*   **Result:** the first run of the workflow (PR #74) failed on Linux and macOS because the scripts had no executable bit, and on Linux because the AppImage runtime rejects the app's options after `--appimage-extract-and-run`; after the fixes (`bash` calls, `APPIMAGE_EXTRACT_AND_RUN=1`) the four jobs passed, each with its install or mount and a quick-preset run; the Windows uninstaller was checked too.
*   **Limit:** only the command line was run in CI, not the window. No icon on Windows and macOS (the Linux AppImage has an SVG), a console window shows behind the app on Windows, no `.msi` or `.deb`, no signing. The hosted ARM Linux runner worked in the run above; the repository was public then (checked on 2026-12-17), and GitHub's rule that these runners are free for public repositories only is from memory, not checked. The macOS build runs on an Apple Silicon runner, so the Intel half is built by cross-compiling and never run in CI.


D78: the Windows app has no console window; a second program is the console one
-------------------------------------------------------------------------------
*   **Decision:** `otfft-bench.exe` is built for the Windows GUI subsystem in release builds (`windows_subsystem = "windows"`, not in debug builds or tests), so starting it from the Start menu opens only the window. Given arguments it attaches to the console of the program that started it (`bench-app/src/console.rs`: `AttachConsole`, then `CONOUT$` as the missing standard output and error; handles that are already redirected stay) and runs the command line of UI-16. The command line lives in `cli.rs`, which a second program, `otfft-bench-cli.exe` (`src/bin/otfft-bench-cli.rs`), also uses; it is a console program. Both are installed; the Start menu has the first. On Linux and macOS there is one program and nothing changes.
*   **Why:** a console program started from the Start menu shows a console window behind the app. The usual single-program workaround (hide the console after start, with a flash) or a window program with an attached console leaves a shell that does not wait for it: the prompt returns at once and the exit code is lost, which is no use to scripts and CI. A second small program (1.6 MB) is the clean way.
*   **Limit:** the window program with arguments and no console (a service, CI) runs without output; its result is the exit code and the file. Two `unsafe` calls on Windows only (invariants in `console.rs`). Checked by hand on one Windows 11 machine and in the installer smoke test (UI-15), not on Windows 10 or in other terminals (Windows Terminal was used).


D79: the C++ OTFFT is loaded with `libloading` and compared like the others
---------------------------------------------------------------------------
*   **Decision:** `bench-core` depends on `libloading` and has one module with the `unsafe` loader, `cpp.rs`. It accepts only `otfft_c_abi_version() == 1`. The comparison times `otfft_c_*_fwd0` on one thread with backend `AUTO` (D72), after checking the result against RustFFT or `realfft`; the rows are `otfft-cpp`. The library is loaded from a path given by the user (window: *Choose file...* or a typed path, `--cpp-lib`); the download (UI-21) is a separate step.
*   **Why:** hand-written `dlopen` and `LoadLibrary` calls would be two more `unsafe` blocks per system for no gain; `libloading` is small and covers all three. One thread and `fwd0` make the numbers comparable with the otfft-rs rows (no scale, in place, same input refill). `AUTO` is what a user of the C++ library gets; AVX-512 is opt-in there (up to `v11.6.0-rc3`; corrected in D126).
*   **Limit:** one thread only; no AVX-512 or explicit backend rows from the C++ library yet; the file dialog (`rfd`, on its own thread) and the typed path are the only ways to name the file; the library's OpenMP runtime must be on the machine. No speed claim is made here, see `docs/benchmarks.md` for what was measured.


D80: the download of the C++ OTFFT: `ureq`, the release list and the manifest, a plan first
-------------------------------------------------------------------------------------------
*   **Decision:** `bench-core/src/fetch.rs` uses `ureq` (HTTPS with `rustls`) and `sha2`. Step one, `plan`, reads the list of releases from the GitHub API and the `manifest.json` of the newest release that has one, and returns what would be fetched; step two, `download`, fetches, checks size and SHA-256 in memory, and renames a temporary file into `<data folder>/cpp/<tag>/<install_name>`. Both steps are behind a button (window) or a flag (`fetch-cpp`, `--yes`). The hash comes from the manifest of the same release, not from the app: the app pins nothing for the C++ library (D72), and a manifest that is wrong is as wrong as the release.
*   **Why:** UI-21: the user sees what is fetched before it is; the files are chosen by `os`, `arch` and `role` so a renamed file still works; a file that differs is never stored, so the loader of D79 only sees checked files. `webpki-roots` (licence CDLA-Permissive-2.0) is added to the accepted licences of `packaging/about.toml`.
*   **Limit:** the manifest and the files come from the same server, so the SHA-256 guards against a damaged or swapped file, not against a compromised release; signing is up to the C++ project. No resume, no progress per file, no proxy settings beyond what `ureq` reads. GitHub's API is used without a token (60 requests an hour per address). The Linux and macOS paths of the download were not run.


D81: FFTW at run time, a pinned archive on Windows, commands elsewhere
----------------------------------------------------------------------
*   **Decision:** `bench-core/src/fftw.rs` loads `libfftw3` with `libloading` and calls the same six functions as `benches/support/fftw.rs` (D11) through pointers; `unsafe` blocks state their invariants. The Windows download is the official `fftw-3.3.5-dll64.zip` of fftw.org, checked against a SHA-256 in the source and unpacked by the `zip` crate, only two entries by name. Elsewhere the window shows package-manager commands and *Look again*. The FFTW row uses `FFTW_MEASURE`, no time limit, out of place, one thread, as `four_way` (D22).
*   **Why:** UI-23 and D67: the app never contains FFTW (GPL); the user fetches it. The pin is of the file seen on 2026-12-17, because fftw.org publishes no hash; an archive that fftw.org changes is refused and needs a new pin in a new release of the app.
*   **Limit:** FFTW 3.3.5 for Windows has SSE2 and AVX code but no AVX2 (its version text says `sse2-avx`), so on a current CPU it may be slower than a current FFTW build: a user can point to another with *Choose file...*. `FFTW_MEASURE` planning at 2^22 takes long and cannot be cancelled. The Windows loader searches the usual DLL path for `libfftw3-3.dll` after the app's own folder. No speed claim is made here; the numbers in a run are for that machine and run only (UI-8). Linux and macOS paths of the loader ran in CI only.


D82: the Profile preset covers every instruction set and thread counts; thread rows run unpinned
-------------------------------------------------------------------------------------------------
*   **Decision:** `Preset::Profile` has the jobs of Standard and a `Scope` (`run.rs`): `all_isas` times, besides `Isa::detect()`, every `Isa` that `is_available()` says the CPU can run (each class at powers of two, complex and real, and for complex a default-class row from `ComplexFft::with_isa` for the other sets); `threads` is 2, 4, 8 ... below the number of logical CPUs, and that number, for `ComplexFft::new(n).with_threads(t)` at powers of two from 2^19 (`THREADS_MIN_LEN`). Rows keep the profile format (D75): `isa` names the instruction set, `threads` the count, `class: null` the default class; the `new` row of the detected set on one thread is the row that the window's main table shows. While thread rows are measured the pin and the raised priority are let go and put back (D76).
*   **Why:** UI-2 and UI-4: a profile for the maintainers needs the other instruction sets, so that a CPU without AVX2, or the choice of `Avx2Fma` against `Avx2`, can be judged from one file, and the thread rows show where `with_threads` pays on that machine. A pinned measuring thread would keep a plan's worker threads on one CPU (Linux threads inherit the mask), and the numbers would show the pin and not the plan.
*   **Limit:** no thread rows for the real transform (no `RealFft::with_threads`) or for other classes or sets; the thread rows are noisier (the measuring thread is not pinned and other threads of the system compete). The detected instruction set is measured first, so the `new` row stays the first of its length. The run time is in B53 and is for one machine.

D83: progress and time left of the benchmark app go by estimated work
---------------------------------------------------------------------
*   **Decision:** each job gets a weight from its number of measurements and from `n log2 n` (`run::job_weight`). The progress bar shows the weight that is done, and the time left is the elapsed time scaled by the weight that is not.
*   **Why:** UI-1. The lengths of a preset differ in cost by orders of magnitude, so "12 of 50 lengths" says little about the time left. Measuring first for a better estimate would make every run longer.
*   **Limit:** the weights are rough and not calibrated per machine; the estimate corrects itself only as lengths finish.

D84: a custom run is jobs and a scope, like a preset
----------------------------------------------------
*   **Decision:** the form of the window (`custom::Custom`) is checked and turned into jobs and a `run::Scope`, and runs through the same code as the presets. `Scope` gained `samples` (the repeats of UI-2: samples per measurement, odd and 3 or more) and `reference` (whether RustFFT and `realfft` are timed). The profile has `preset: "custom"` and no new keys.
*   **Why:** UI-2 without a second measuring path. An odd count keeps the median a measured sample, and 3 is the least for which the noisy rule of D76 can drop the smallest and the largest. A result is checked against RustFFT or `realfft` whether they are timed or not (UI-3).
*   **Limit:** another number of samples than 7 is not the method of UI-3, so such numbers should not be put next to those of `four_way`.

D85: the measuring method is a crate of its own
-----------------------------------------------
*   **Decision:** the timing loop, the random input and the error measure moved from `bench-core` to `bench-measure` (`otfft-bench-measure`, no dependencies, `publish = false`). `bench-core` re-exports it as `measure`; the library has it as a dev-dependency, and `benches/four_way.rs` uses it instead of its own copy.
*   **Why:** UI-3 and UI-18: the numbers of the app and of `four_way` are put next to each other, so they must be taken the same way. A dev-dependency on `bench-core` would have brought serde, ureq and zip into `cargo test` at the root. The two copies were the same when they were merged, so the method did not change.
*   **Limit:** what is around the loop stays separate: the plans, the pinning of the app (D76), and the reference of the real transforms (`realfft` in the app, FFTW in `four_way`).

D86: thread rows for the classes, the instruction sets, the C++ OTFFT and FFTW
------------------------------------------------------------------------------
*   **Decision:** at each thread count the benchmark app times `new`, with classes every class on the detected instruction set, with all instruction sets the default class on the others, and the C++ OTFFT (`otfft_c_complex_create_threads`) and FFTW (`fftw_plan_with_nthreads`) where they are loaded. Classes are not crossed with the other instruction sets. Once a threaded plan may exist, the code of the C++ library and of FFTW's threads stays loaded until the process ends.
*   **Why:** UI-4. Crossing classes and sets would multiply the longest rows by the number of sets; with this selection a Profile run with both libraries took 16 minutes on a 24-thread machine (B54). OpenMP and FFTW keep worker threads waiting after a transform, and unloading their code crashes the process (seen as a SIGSEGV in the test of the C++ loader).
*   **Limit:** complex only (`RealFft` has no `with_threads`); RustFFT has no threads; an FFTW without `libfftw3_threads` gives no threaded rows.

D87: the bar chart of the benchmark app shows relative times
------------------------------------------------------------
*   **Decision:** the results can be shown as grouped bars, one group per length and one bar per library, with the height the library's median divided by that of otfft-rs and a line at 1. The line chart stays the default.
*   **Why:** UI-6. The times of one run span about six orders of magnitude: bars of them are invisible at the short lengths on a linear axis, and on a logarithmic one their length means nothing. The ratio is also what the table shows.
*   **Limit:** a length where otfft-rs has no correct time has no bars; the classes are in the line chart only.

D88: one design for the benchmark app's window
-----------------------------------------------
*   **Decision:** the names, colours, number formats and building blocks of the window live in one module, `bench-app/src/style.rs`, and every part of the window is drawn with them (UI-24). The layout is a header, a setup panel on the left, the results in the middle and a status bar. The library colours are the first four slots of the categorical palette of the dataviz guidance, and the state colours are its status colours.
*   **Why:** the window had grown part by part: a library had three spellings (`rustfft`, `RustFFT`, `rustfft (ns)`), the plot chose colours itself so a library could change colour between views, times were whole nanoseconds up to eight digits, and the two library lines and the three dialogs each had their own arrangement. The palette slots were checked with the guidance's validator against egui's surfaces (light `#f8f8f8`, dark `#1b1b1b`): they pass the colour-blind and normal-vision separation in both themes; three of them are below 3:1 contrast in the light theme, so a series is never told by colour alone (legend names, table, swatch beside the name).
*   **Rejected:** keeping a typed path field for the C++ library next to the file dialog: neither FFTW nor any other row had one, and the dialog and *Get...* cover the cases. Colouring status text: the warning colour is unreadable as text on the light theme, so the colour is on the icon only.

D89: the machine summary is read from the system without new dependencies
--------------------------------------------------------------------------
*   **Decision:** `bench-core/src/machine/sys.rs` reads the facts of UI-9 itself: CPUID on x86-64, sysfs and `/proc` on Linux, a few `kernel32`, `ntdll` functions on Windows, and the `sysctl` command on macOS. Every new key of the profile's machine is optional (`#[serde(default)]`), and a value the system does not give is missing, not zero. Caches are listed once per kind and level with the number of copies (`L3 16 MiB ×4`), from cpu0 on Linux.
*   **Why:** a crate like `sysinfo` would bring many dependencies for four numbers, and none of them gives the CPUID family and model or the Rosetta flag in one place. The profile format stays version 1 because readers ignore unknown keys and the new ones may be missing. A profile from emulation is kept and marked, as UI-9 asks.
*   **Limit:** only the Linux path ran; the Windows and macOS code was compiled with clippy for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`. Hybrid CPUs (P- and E-cores) are counted together: telling them apart is UI-5. On Linux the caches of cpu0 stand for all cores.

D90: a tuning table from a profile takes the smallest median; noisy rows refuse it only where they could change the winner
-------------------------------------------------------------------------------------------------------------------------
*   **Decision:** `otfft-bench profile-to-tuning` (`bench-core/src/tuning.rs`) picks, per instruction set and power-of-two length, the class whose complex single-thread row has the smallest median. A wrong class row refuses the profile. A noisy one refuses it only when it is the fastest class or within 5% of it; a slower noisy row cannot change the winner and is named in the comments. Every reason for a refusal is printed; there is no option to skip them. Ties within 5% are written as comments, as `ffttune` does (TUN-5).
*   **Why:** UI-13 first said that any noisy row refuses the profile. On the Ryzen 9 3900X (Ubuntu 26.04.1, rustc 1.100.0, `otfft-bench run --preset standard`, 114 class rows a run) none of four runs was clean: each had 1 to 4 noisy class rows, so no profile would ever have given a table. With this rule one of the four gave a table. A table is meant to go into the library for a CPU, so where the noise could decide the winner, the maintainer asks the sender to run again rather than guessing.
*   **Limit:** in those four runs the winner changed between runs at 6 of 19 lengths, at 3 of them with no noisy row at all; every change was between classes less than 7% apart in the first run. The noisy flag does not catch such near-ties; the tie comments show them. The profile's median of 7 samples of a forward transform is not `ffttune`'s measure (forward and inverse, scaled, median of batches). Only the classes of the complex transform on one thread, as the tuning file has (TUN-6). A profile from emulation (UI-9) is not refused; the emulation is named in the comments, so the maintainer can drop the table.

D91: the power and core conditions of a run are recorded and warned about, not changed
--------------------------------------------------------------------------------------
*   **Decision:** `bench-core/src/power.rs` reads, at the start of a run, the power source, the power plan or governor, whether that setting saves energy, the CPUs the process may use and the kind of the pinned core, and at the start and the end a counter of thermal throttling; they go into `settings.power` of the profile (every key optional, format version 1). The window and the command line show them and warn where one may hold the CPU back. Nothing is changed: not the plan, the governor or the core.
*   **Why:** UI-5 asks for the things that spoil a number to be recorded. A profile from a laptop on battery, in a power-saving plan or on an efficiency core looks like a slow CPU unless the file says otherwise. Changing the plan needs privileges and would outlast a crashed run. As in D89, the facts come from the system without new dependencies: sysfs on Linux, `kernel32` and `powrprof` on Windows, `pmset` on macOS. On Windows the plan is recognised as *Power saver* by its identifier, because its name is translated. On Linux the governor alone is not a warning, because `powersave` is the default of the `intel_pstate` and `amd-pstate` drivers; the energy preference `power`, a low-power platform profile, or boost off are.
*   **Limit:** only the Linux path ran, on a desktop with one core kind; the Windows and macOS code was compiled with clippy for their targets. Throttling is counted only by Intel CPUs on Linux. The core kind is that of the CPU the scheduler had put the thread on (D76): the app does not choose a performance core. The allowed CPUs come from `available_parallelism`, which does not see a CPU quota of a container on every system.

D92: noisy rows are repeated by measuring their lengths again and replacing only them
-------------------------------------------------------------------------------------
*   **Decision:** `run::noisy_jobs` gives the kinds and lengths with a noisy row, the run measures those jobs again with the scope and options of the first run, and `run::replace_noisy` puts each new row in place of the noisy row with the same key (kind, length, library, instruction set, class, threads). Rows that were not noisy are kept even where the repeat measured them again. The window offers it in the status bar as long as noisy rows are left; the command line has `run --repeat-noisy`, once. The profile keeps the settings of the first run.
*   **Why:** UI-5 asks for noisy measurements to be offered again. A job is the unit the run knows how to measure, so a length is measured whole; picking single rows out of a job would need a second way to plan each library. Keeping the rows that were steady the first time means a repeat can only remove noise, not trade one set of numbers for another. The window keeps the options of the last run, so a library switched off since is still measured again.
*   **Limit:** a repeat costs the whole length, with every class, set and thread count of the scope. Rows of a repeat are taken at a later time, so a profile can mix rows from before and after a change in the machine's state (temperature, background load); `settings.power` records only the first run's conditions.

D93: one icon, the FFT butterfly, rendered into each system's format and committed
----------------------------------------------------------------------------------
*   **Decision:** the app icon is the FFT butterfly (two crossing lines between four dots) on a dark tile with a lighter edge; the library's logo is the same mark without the tile. `packaging/icons/make-icons.py` renders `packaging/icon.svg` with Inkscape and writes the `.ico` and `.icns` itself (both are containers of PNGs); the outputs are committed. On Windows the icon is built into the executables with `winresource`, a build dependency of `bench-app` on Windows only.
*   **Why:** UI-14 lacked icons for Windows and macOS, and the window showed none. Of three drafts (the butterfly, spectrum bars, a wave turning into bars) the butterfly is the one that says FFT and still reads at 16 pixels; the user chose it. Committing the outputs keeps Inkscape and Python out of the build and the release workflow. Writing `.ico` and `.icns` in the script avoids ImageMagick and `iconutil`, which would tie the step to one system. The library keeps no dependencies (rule 3); only the app gets a build dependency, and only for Windows.
*   **Limit:** the icon was checked as rendered images at 16 to 256 pixels on light and dark backgrounds, not yet in Explorer, the Dock or a Linux desktop. The tile is drawn for both themes, not as separate light and dark icons. Signing is still missing (D69).

D94: a `.deb` built with `dpkg-deb` alone, with the window's run-time libraries named by hand
---------------------------------------------------------------------------------------------
*   **Decision:** `packaging/linux/make-deb.sh` lays out the package tree and calls `dpkg-deb --root-owner-group --build`; there is no `debian/` source package and no `cargo-deb`. `Depends` is the output of `dpkg-shlibdeps` for the binary plus `libegl1, libgl1, libxkbcommon0`; `Recommends` lists the Wayland and X11 libraries; `Suggests` FFTW. The binary is stripped. The `.desktop` file has one main category (`Development`), as `desktop-file-validate` asks.
*   **Why:** UI-14 asked for a `.deb`, and on GNOME with Wayland the dock shows an app's icon only from an installed `.desktop` file (the window's own icon is ignored there; the AppImage shows a gear). A package that installs the entry and the icon fixes that without a separate install step. `dpkg-deb` is on every Debian and Ubuntu machine, including the runners; `cargo-deb` would be one more tool to install for a single call. The graphics libraries are opened with `dlopen` by `winit` and `glutin`, so `dpkg-shlibdeps` cannot see them and they are named in the script.
*   **Limit:** the lowest glibc it accepts is that of the build machine (the release builds on `ubuntu-latest` and `ubuntu-24.04-arm`). The package is built for Debian and Ubuntu, not checked with `lintian`, and unsigned. The maintainer field names the repository, not an address (the profile address is still open, UI-12).

D95: the CSV export starts with the columns of `four_way` and adds the app's after them
----------------------------------------------------------------------------------------
*   **Decision:** `bench-core/src/csv.rs` writes `library,kind,category,n,median_ns` as `benches/four_way.rs` prints them (its library names, its size categories, the median to 0.1 ns), then `isa,class,threads,correct,noisy`. Every measurement of the profile is a line; a wrong one has an empty median. The window, `run --csv` and `profile-to-csv` use the same function.
*   **Why:** UI-6 asks for the columns of `four_way`, so that the numbers of the app and of `cargo bench` can be put side by side (UI-3). The app has rows that `four_way` does not (each class, instruction set and thread count), and without the extra columns those lines could not be told apart. Columns after the fifth do not disturb a reader that picks columns by name or by position.
*   **Limit:** the file has no machine or versions: those are in the profile (UI-8). A length of a custom run that is not a power of two, smooth or prime is `other`, which `four_way` never prints.

D96: the Windows installer is an MSI built with WiX 5.0.2, for the current user or all users
--------------------------------------------------------------------------------------------
*   **Decision:** `packaging/windows/otfft-bench.wxs` and `make-installer.ps1` build `otfft-bench-<version>-windows-x86_64.msi` with WiX 5.0.2 and its UI extension, after the MSI of the maintainer's xml-atlas-rs: `Scope="perUserOrMachine"` with the `WixUI_Advanced` dialogs (for the current user without administrator rights, or for all users), a fixed upgrade code with `MajorUpgrade` (a new version replaces the old in place), the licence as Rich Text, the icon, and an advertised Start menu entry. Without the dialog (`msiexec /qn`) it installs for the current user into `%LocalAppData%\Programs\otfft-bench`. The Inno Setup `.exe` is gone; the portable `.zip` stays. The release workflow installs WiX as a .NET tool, and its smoke test installs the MSI with `msiexec`, checks the files and the Start menu entry, runs both programs, and removes it with `msiexec /x`.
*   **Why:** the maintainer asked for an MSI only, with WiX 5.0.2 as in their other projects. An MSI is what administrators can deploy and what Windows lists and removes like any other program; one installer is less to keep working than two. This supersedes the Windows part of D77, which had chosen Inno Setup as less work for a per-user install.
*   **Limit:** built and tested only by the workflow (WiX builds MSIs on Windows), not by hand on a clean machine; the dialogs were not clicked through. An earlier Inno Setup install is not removed by the MSI (different installers); none was released. Unsigned (D69).

D97: throttling is seen as a fall of the pinned CPU's clock and as a limit the system reports
--------------------------------------------------------------------------------------------
*   **Decision:** `power::ClockWatch` reads the clock of the pinned CPU after each length and keeps the largest fall from an earlier peak to a later low; a fall of 15% (`CLOCK_FALL`) or more is a warning. Windows also reports each processor's clock limit, and an Intel Mac `CPU_Speed_Limit`; a limit below full speed is `speed_limited`. Intel's throttle counter on Linux (D91) stays.
*   **Why:** UI-5 lacked throttling outside Intel on Linux. Every system can tell the clock without privileges, and a CPU that gets too hot or hits a power limit runs at a lower clock, whoever made it. Measuring the fall after a peak, not the lowest value, keeps the clock rising at the start of a run from looking like throttling. 15% is above the dip a single busy core shows on a cooled desktop (4%, seen on the Ryzen 9 3900X).
*   **Limit:** a lower clock can have other causes (another busy core sharing the boost budget, the governor), so the warning says the numbers may be lower, not why. The clock is read between lengths, not during them, and not while the pin is let go. Windows' `CurrentMhz` is known to stay near the base clock on some versions, so the limit is the more useful of its two values; neither was seen on a real machine. Apple Silicon Macs report neither.

D98: the real FFT runs its complex transform of half the length on threads
-------------------------------------------------------------------------
*   **Decision:** `RealFft::with_threads(t)` (and `with_threads_from`, `threads`, `is_two_phase`) applies `ComplexFft::with_threads` to the complex transform of length `n / 2` inside; the split step stays on the calling thread. So threads act from `n = 2 * ComplexFft::THREADS_MIN_LEN` (2^20). The benchmark app times the real transform on threads at powers of two from 2^20 (`has_thread_rows`, `real_thread_rows`): `new` and, with classes, every class on the detected instruction set. The C++ OTFFT and FFTW are not timed on threads for the real transform.
*   **Why:** UI-4 lacked it, and the complex transform is most of the work of the real one (D41), so its two-phase plan is where threads pay. The threshold follows from that plan's, so no second constant to tune. On the Ryzen 9 3900X it takes 0.37x to 0.80x of the one-thread time at 2^20 to 2^23 (B55).
*   **Limit:** the split step is not parallel, which caps the speed-up (about 2x at 12 threads, B55). Lengths that are not powers of two get the one-thread mixed two-phase plan (D60) as before, and the app does not time them on threads. The comparison libraries' real transforms on threads would need their loaders to plan them (FFTW `plan_dft_r2c_1d` with threads, the C++ `RealFFT` with OpenMP).

D99: the time a run is done at, in local time, from the system without a date library
------------------------------------------------------------------------------------
*   **Decision:** with a minute or more left, the time left (D83) comes with the local time of day the run ends at, rounded to the minute: `about 12 min left · done around 14:32`, `tomorrow` or `in N days` past midnight. The window shows it under the progress bar, and `run` on the command line after each length. `bench-app/src/clock.rs` gets the local time of day from `localtime_r` (Linux, macOS, 64-bit) or `GetLocalTime` (Windows) and adds the time left; elsewhere only the time left is shown.
*   **Why:** the maintainer asked for an ETA. A Profile run takes a quarter of an hour (B54), and "done around 14:32" tells when to come back without doing the sum. The app needs one time of day, which two system calls give; a date library (`chrono`, `jiff`, `time`) would bring its time zone database for that.
*   **Limit:** the end time is as good as the estimate of the time left (D83), which is rough at the start of a run. A change to or from summer time during the run is not taken into account. Shorter than a minute shows no clock time, as the estimate is then within its own error.

D100: profiles are sent as a GitHub issue with an issue form, not by e-mail
---------------------------------------------------------------------------
*   **Decision:** after saving, *Report on GitHub* opens `https://github.com/glaure/otfft-rs/issues/new?template=profile.yml&title=...` and shows the saved file; the user drags it into the form and submits. The form (`.github/ISSUE_TEMPLATE/profile.yml`) labels the issue `profile`, asks for the file (required) and optional notes, and says what the file holds and that the issue is public. The `mailto:` link, the profile address (`OTFFT_BENCH_PROFILE_ADDRESS`, the repository variable `PROFILE_ADDRESS`) and the copy buttons are gone. This supersedes D68.
*   **Why:** D68 chose e-mail because the repository was private, so outsiders could not open issues; it is public now. An issue needs no address to choose or keep, collects the profiles in one place where they can be discussed and fed to `profile-to-tuning`, and needs no mail program. GitHub accepts `.json` attachments up to 25 MB (its documentation, read 2026-12-18); a Standard profile is about 150 KB. The maintainer chose to replace e-mail rather than offer both.
*   **Limit:** the sender needs a GitHub account, and the profile is public (it holds no host name, user name or path; checked on a real file). A link cannot attach the file, so one manual step stays. The label is applied by the form only if a `profile` label exists in the repository. The form is read from the default branch, so it works once this is merged.

D101: FFTW's real transform is timed on threads like its complex one
--------------------------------------------------------------------
*   **Decision:** `Fftw::real_plan_threads(n, t)` plans `fftw_plan_dft_r2c_1d` with the thread count set for that plan and put back to 1 afterwards, under the planner lock, as `complex_plan_threads` does (D86). The real thread rows (D98) add an FFTW row for each count where FFTW's threads library is loaded.
*   **Why:** the real transform on threads (D98) had only otfft-rs rows, so its numbers had nothing to compare with. FFTW's loader already had the threads library and the pattern for the complex transform; the real plan needed the same few lines. On the Ryzen 9 3900X FFTW takes 0.51x to 0.81x of otfft-rs's time on 1, 4 and 12 threads at 2^20 to 2^22 (B56).
*   **Limit:** only where FFTW comes with its threads library (`libfftw3_threads`, or the Windows DLL that has both). The C++ OTFFT's real transform is still not timed on threads: its loader has no real plan with a thread count.

D102: the C++ OTFFT's real transform is timed on threads like its complex one
-----------------------------------------------------------------------------
*   **Decision:** `Cpp::real_plan_threads(n, t)` calls `otfft_c_real_create_threads` with `t` (the loader called it with 1 before), refuses 0 and keeps the library loaded once more than one thread was used, as `complex_plan_threads` does (D86). The real thread rows (D98) add a C++ row for each count.
*   **Why:** with D101 only the C++ library was missing from the real thread rows, and its C interface already had the function. On the Ryzen 9 3900X the C++ library takes 0.44x to 0.69x of the time of otfft-rs on 1, 4 and 12 threads at 2^20 to 2^22, and gains more from threads (2.8x at 2^20 on 12 threads, otfft-rs 1.9x; B57), so its real transform on threads is the reference for D98's.
*   **Limit:** the C++ library runs short lengths on one thread whatever the count (CAPI-9); from 2^20, where the rows are, it uses them. Why it gains more was not looked into.

D103: a minimal menu bar for files and settings; a saved profile can be opened again
-----------------------------------------------------------------------------------
*   **Decision:** the window gets a menu bar with two menus. *File*: *Open profile...*, *Save profile...*, *Export CSV...*, *Report on GitHub*, *Show file*, *Quit*. *Settings*: *Pin to one CPU and raise priority* and the theme (*System*, *Light*, *Dark*). The file buttons leave the status bar; the pin checkbox leaves the run panel, which says when pinning is off. *Open profile...* is new: a saved profile replaces the results on screen, with a note naming the file and its machine and a warning when that is another machine; repeating its noisy rows is not offered.
*   **Why:** the maintainer asked for a minimal menu for settings and for loading and saving benchmark data. Files and settings are what a desktop user looks for in a menu; the run and the libraries to compare with are used on every run and stay visible in the left panel (the maintainer chose to keep *Compare with* there). Opening a profile lets a saved run, or one attached to a profile issue (D100), be looked at in the same charts without running it again. Showing one profile at a time keeps UI-8: numbers of different runs or machines are never put side by side.
*   **Limit:** the theme is not kept when the app closes (the app keeps no settings file). No keyboard shortcuts. Opening a profile does not compare it with this machine's run; that would break UI-8.

D104: the theme is kept in a settings file of the app's own, not with eframe's persistence
-----------------------------------------------------------------------------------------
*   **Decision:** choosing a theme under *Settings* writes `theme = system|light|dark` to `settings.txt` in the app's data folder (`fetch::data_dir`: `%LOCALAPPDATA%\otfft-bench`, `~/Library/Application Support/otfft-bench`, `~/.local/share/otfft-bench`), where the downloads already are; the window reads it as it opens. One `key = value` per line; unknown lines are kept and ignored, so later settings can join. A file that cannot be written gives a warning in the status bar and changes nothing else. Ctrl+O and Ctrl+S (`Modifiers::COMMAND`, Cmd on macOS) open a profile and the save review.
*   **Why:** the maintainer asked to remember the theme (D103 left it out) and for the two shortcuts. eframe's own persistence needs its `persistence` feature, which brings `ron` and `serde` derives for eframe and stores the whole window state under its own name; one line in the folder the app already uses is less, and readable by hand.
*   **Limit:** only the theme is kept, not the pin setting, the preset or the libraries' choices. The file dialog that Ctrl+O opens is not tested (it is the system's).

D105: the README picture is drawn by the app itself, from a saved profile
-------------------------------------------------------------------------
*   **Decision:** `OTFFT_BENCH_SCREENSHOT=<file.png>` (with `OTFFT_BENCH_OPEN=<profile.json>`) makes the window open the profile, wait ten frames, take a screenshot of itself with eframe's `ViewportCommand::Screenshot`, write it as a PNG with the `image` crate, and close. `docs/bench-app.png`, shown in the README, is a Standard profile of the Ryzen 9 3900X with the C++ OTFFT and FFTW, made this way. Opening a profile now names it by its file name in the status bar.
*   **Why:** the maintainer asked for a screenshot in the README. GNOME on Wayland lets no outside program capture the screen, and no virtual X server was installed; the app can always picture itself, and the picture can be made again the same way when the window changes. The maintainer chose this over a screenshot by hand. `image` with only `png` is the crate and feature set eframe already builds, so no new crate is downloaded or compiled.
*   **Limit:** the picture is in the theme the window uses (here *Light*, from `settings.txt`). The left panel shows the libraries as this start found them (the C++ OTFFT *not loaded*, as the app does not look for it on its own), not as in the profile. Only run on Linux.

D106: the split steps of the real FFT run on the threads of its half plan
-------------------------------------------------------------------------
*   **Decision:** when the complex transform inside `RealFft` runs on `t > 1` threads (D98), the split steps do too, in `t` pieces. Forward: bin 0 first, then the bins 1 to N/4 in even-sized pieces starting at odd bins (as the AVX2 pairs need); a bin `k` reads and writes only the indices `k`, `M - k`, `M + k` and `N - k`, so disjoint pieces touch disjoint values, and the threads share one pointer to the spectrum (`Shared`, the only `unsafe` added; the invariant is next to it). The AVX2 forward split takes the range of bins and the pointer. Inverse: the pre-pass and the copy to the real output in pieces of both halves, with safe slices. One thread is the same code as before, in one piece. Threads are `std::thread::scope`, as in the two-phase transform (D48).
*   **Why:** D98 left the split on the calling thread, and B57 showed the C++ OTFFT gaining more from threads (2.8x at 2^20 on 12, otfft-rs 1.9x). On the Ryzen 9 3900X the forward transform takes 0.77x to 0.78x of its earlier time on 12 threads at 2^20 and 2^21, the inverse 0.90x (B58).
*   **Limit:** the split was about 1 ms of the 3.9 ms at 2^20 on 12 threads; the larger part is the complex transform of half the length, which gains only about 2x on 12 threads (B58), and at 2^22 the change is within the noise. The threads are started for every call (two to three `thread::scope`s per transform), which costs more the more threads there are. Not looked into: why the forward transform on threads takes longer than its half complex transform plus a one-thread split at 2^21 and 2^22.

D107: the two phases of the threaded transform run in one scope, with a barrier between them
--------------------------------------------------------------------------------------------
*   **Decision:** `TwoPhase::run` starts its threads once per call: one `std::thread::scope`, worker `w` runs phase 1 on its block of `r`, waits on a `std::sync::Barrier`, then runs phase 2 on its block of `k`. The number of workers is the larger of the two phases' block counts; a worker without a block in one phase only waits. The rows are no longer cut into lists of slices per block (`column_blocks`, a `Vec` per row): the workers share pointers to the input, `y` and `x` (`Shared`) and take the slice of a row where they read or write it. The tiles are allocated once per worker instead of once per block.
*   **Why:** a measurement of the earlier code at 2^20 on 12 threads (3.83 ms) found the last thread starting 0.37 ms and 0.33 ms late in the two scopes (an empty scope of 12 threads costs 0.31 ms on the Ryzen 9 3900X) and 0.2 ms building the row lists. With one scope and no lists the complex transform takes 0.87x to 0.88x of its earlier time at 2^19 and 2^20 on 12 threads, 0.98x at 2^21; the real FFT 0.92x to 0.93x at 2^20 and 2^21 (B59).
*   **Safety:** the only `unsafe` is taking slices through `Shared`. In phase 1 a worker reads the input (never written in the call, or `x` before anyone writes it) and writes only the columns `[w C1, (w+1) C1)` of each row of `y`; in phase 2 it reads all of `y`, which no one writes after the barrier, and writes only the columns of its block of `k` in each row of `x`; `x` is not read in phase 2 unless it is the input, which phase 1 finished before the barrier. Blocks of different workers are disjoint, so no two threads write the same value and no value is read while written. The tests of CFFT-16 (lengths 4 to 2^11 on 1 to 64 threads against the direct sum, `process_from` included) run this path.
*   **Limit:** the threads are still started for every call; a pool that lives with the plan could save up to the rest of the start-up time (about 0.35 ms at 2^20 on 12 threads) but needs more `unsafe`. The blocks are still uneven (the slowest about 1.2x the mean), and the transform is limited by memory bandwidth: across all threads phase 1 does 2.4x and phase 2 1.8x the work of one thread.

D108: the threads of a two-phase plan are kept with the plan, each on a core of its own
---------------------------------------------------------------------------------------
*   **Decision:** a two-phase plan with more than one thread holds a `Pool` of its `workers - 1` threads. They start on the plan's first call and wait on a condition variable between calls; a call hands them the job and runs worker 0 itself, and returns only when all are done (also when a part panics, which is raised again in the caller). The pool is dropped with the plan, which stops and joins the threads; a clone gets threads of its own. A call that finds the pool in use (a plan shared between threads) runs on `std::thread::scope` as before. Each kept thread is pinned to one core (all its logical CPUs) on Linux (`sched_setaffinity`, the siblings from `/sys/devices/system/cpu`) and on 64-bit Windows (`SetThreadAffinityMask`, the cores from `GetLogicalProcessorInformation`): the cores the calling thread may use at the first call, the caller's own core last, one per thread and round again when there are more threads than cores. Elsewhere (macOS, other systems) the threads are not pinned.
*   **Why:** after D107 the threads were still started on every call (about 0.35 ms at 2^20 on 12 threads). Kept threads without pinning were 0.64x to 0.75x at 4 threads but uneven at 12: a kept thread stays where the system first put it, and when two shared a core (siblings) the plan was slow for its life (2.35 ms per call with none sharing, 3.2 to 3.6 ms with one or two pairs, 3.44 ms before); spinning for 200 us before sleeping did not change that. The maintainer chose to spread the threads. With them on their own cores the complex transform takes 0.64x of its earlier time at 2^20 and 0.80x at 2^21 on 12 threads, 0.68x to 0.89x on 24, 0.62x to 0.97x on 4; the real FFT 0.77x to 0.85x from 4 threads (B60).
*   **Safety:** the job borrows the call's buffers, so the threads get it with its lifetime erased (`transmute` of the pointer); `Pool::run` cannot return or unwind before every thread has finished with it (`Wait` waits on drop). The OS calls write only into local buffers of the size they are given (the 128-byte `cpu_set_t`, a buffer of the length Windows asked for).
*   **Limit:** the library now sets the CPU affinity of threads it starts; it never changes the caller's, and stays inside the CPUs the caller had at the first call (a caller pinned to one CPU keeps all threads there). A caller whose affinity changes later keeps threads with the old cores until the plan is dropped. Idle threads cost no CPU but stay alive with the plan. At 4 threads the pinned threads gain less than unpinned ones did (0.87x against 0.64x at 2^20), not looked into; the four cores picked first may share a cache. Windows uses the caller's processor group only (up to 64 logical CPUs) and is only compiled here; macOS has no affinity call and keeps the placement of the system. The real FFT's split steps (D106) still use `thread::scope`.

D109: the split steps of the real FFT run on the kept threads of its half plan
-------------------------------------------------------------------------------
*   **Decision:** the pieces of the forward and inverse split (D106) run on the pool of the half plan (D108) instead of a `thread::scope` per step: `ComplexFft::run_pieces(pieces, f)` gives thread `i` of the `w` kept threads the pieces `i`, `i + w`, ...; a plan without kept threads runs one piece on the calling thread, or starts a thread per piece as before. The inverse's jobs (pieces of slices) are taken from one slot each, so they stay safe code.
*   **Why:** D108 kept the threads of the half plan, but the split steps still started threads (up to three scopes per call). On the Ryzen 9 3900X the inverse takes 0.82x to 0.94x of its time on 12 and 24 threads at 2^20 to 2^22 and 0.86x on 4 threads at 2^20; the forward 0.88x to 1.00x on 12 and 24 threads (B61).
*   **Limit:** on 4 threads the forward transform at 2^21 and 2^22 takes 1.06x of its earlier time, in all three runs (B61); the threads that the scopes started could land on any core, the kept ones are pinned to the first cores (D108), as with the 4-thread result there. Not looked into.

D110: the kept threads take cores from each cache group in turn, given out group by group
-----------------------------------------------------------------------------------------
*   **Decision:** `affinity::cores(k)` gives at most `k` cores. They are chosen one from each group of CPUs that share the last cache in turn (Linux: the cache index of the highest level in `/sys/devices/system/cpu/cpu*/cache`; Windows: the `RelationCache` records of the highest level), the caller's group last and the caller's core last of all; then they are given to the threads group by group, so threads with neighbouring blocks of data share a cache. A core in no group is a group of its own. With as many threads as cores the set and its order are those of D108.
*   **Why:** D108 took the first cores in order, so 4 threads on the Ryzen 9 3900X (4 groups of 3 cores, 16 MB of L3 each) shared one or two groups; they gained less than unpinned threads (D108), and the real forward transform lost 6% on 4 threads with D109. Choosing the cores across the groups: the complex transform on 4 threads takes 0.66x of its time at 2^20 and 0.77x at 2^21, the real FFT 0.74x to 0.86x from 2^20 (B62). Handing the chosen cores out across the groups as well (the first try) made 12 and 24 threads 1.08x to 1.16x slower at 2^19 and 2^20, although the cores were the same: neighbouring blocks no longer shared a cache; given out group by group they are back within the noise.
*   **Limit:** the complex transform at 2^19 on 4 threads takes 1.06x (2.37 to 2.52 ms, all runs): its 8 MB fit into the L3 of one group, where threads close together did better. Not tuned per length. Windows is only compiled here.

D111: the tiles of a two-phase plan from `new` take the class `new` picks for the tile length
--------------------------------------------------------------------------------------------
*   **Decision:** a plan made by `ComplexFft::new` (flag `default_kernel`) gives the tile plans of its two-phase transform the class `Kernel::default_for_isa` picks for the tile length (`m c`, `r c`, at most 2^15 values): `Dif4` with AVX2 and SSE2, `Dif8` for scalar stages. A plan with a chosen class (`with_kernel`, `with_kernel_isa`, `with_tuning`) keeps that class in its tiles, so the class rows of the benchmark app still time the class they name. The plain plan keeps its class (`Dif8` from 2^20 with AVX2).
*   **Why:** timers in the one-thread transform (scratch, not kept) put 45% of its time at 2^20 to 2^22 in the transforms of the tiles, at 0.30 to 0.32 ns per value and stage, against 0.19 to 0.25 for a whole transform in the cache. The tiles used the class of the whole plan, `Dif8` from 2^20, chosen for data that does not fit in the cache (D23); in the cache `Dif8` takes 0.35 ns per value and stage at 2^13 and `Dif4` 0.23. With `Dif4` tiles the complex transform on one thread takes 0.85x of its time at 2^20, 0.87x at 2^21 and 0.91x at 2^22, on 4 threads 0.81x to 0.92x; 12 and 24 threads are limited by memory and within the noise (B64).
*   **Limit:** `Dit4` tiles were as fast as `Dif4` in the same scratch run (13.6 and 13.2 ms at 2^20, 60.0 and 61.8 ms at 2^22); the rule of `default_for_isa` was kept rather than a new one. The rest of the one-thread time is moving data between memory and the tiles (gather, twiddle factors, scatter: 8.5 ms at 2^20, against 2.6 ms for two copies of the data).

D112: the strips of the two-phase transform start where the buffers' rows fall on a cache line; non-temporal stores from 2^21
-------------------------------------------------------------------------------------------------------------------------
*   **Decision:** the two-phase transform chooses, per call, the column `o` at which its strips start, from the address of the buffer it writes (`grid` in `src/threads.rs`); a strip that runs past the end of a row wraps to its start, so every column is still done once. From 2^21 on x86-64 (`STREAM_MIN`, any number of threads, strips of a multiple of 4 values), the rows of a strip start on a 64-byte line and are written with non-temporal stores (`_mm_stream_pd`, SSE2, part of the x86-64 baseline), each thread ending a phase with an `sfence` before the barrier and before it returns. Below 2^21 a plan on one thread starts its rows 16 bytes past a line and uses plain stores; a plan on two or more threads below 2^21 keeps `o = 0`, as before. A buffer that is not 16-byte aligned, and strips of other widths, keep `o = 0` and plain stores. The streamed copy is a function of its own (`stream_row`, not inlined), so the plain copy compiles as before.
*   **Why:** the C++ library streams the scatter (its D58 from 2^20 on one thread, D59 from 2^21 on several, for 64-byte aligned arrays only). Done as it does it, without choosing the strips, streaming was slower here: both phases 1.48x of the time at 2^20 on one thread, 1.25x at 2^21, 1.18x at 2^22, and only phase 2 still 1.28x / 1.14x / 1.11x; warm or cold caches made no difference. Measuring by the buffers' alignment showed the cause: with plain stores, a buffer on a 64-byte line was already slow on one thread (16.6 ms at 2^20 against 12.5 ms 16 bytes past a line, B65), and streamed rows that do not start on a line split their lines. With the strips placed by the address, the transform takes 0.65x to 0.90x of its time from 2^21 on 1, 4 and 12 threads at both alignments, and a buffer on a line on one thread 0.73x at 2^19 and 0.76x at 2^20 (B65).
*   **Rejected on the way:** shifting the strips below 2^21 with threads too (1.12x at 2^20 on 4 threads, buffer on a line); two copies for every row instead of one where the strip does not wrap (1.17x to 1.24x at 2^20 on 4 threads); the streamed copy inline (1.22x at 2^19 on 4 threads, although nothing was streamed there).
*   **Limit:** the real FFT forward at 2^21 takes 1.01x to 1.02x of its time on every thread count (its half plan of 2^20 is below `STREAM_MIN`); it gains from 2^22 (0.85x to 0.91x). Measured on one machine (Ryzen 9 3900X); other CPUs, and the AArch64 path (no streaming, the shift on one thread only), are not measured. A buffer that is only 8-byte aligned is not placed.

D113: phase 2 of the two-phase transform applies its twiddle factors two at a time with AVX2
-------------------------------------------------------------------------------------------
*   **Decision:** the gather of phase 2 (`twiddle_column` in `src/threads.rs`) computes `W^e = hi[e >> logm] lo[e mod m]`, conjugated for the inverse, and multiplies a value of the row by it. The direction is now a constant of the function (`const INV: bool`) instead of a branch per value, and the exponent `e` grows by `k` from one value to the next instead of being multiplied out. A plan whose instruction set is `Avx2` or `Avx2Fma` uses `twiddle_column_avx`: two values per step in one 256-bit register, the products with `addsub` (no fused multiply-add, so both instruction sets share it); the result is the scalar one to 1e-14.
*   **Why:** the C++ library has the same scalar loop, but with its lengths fixed at compile time. Ours, with run-time lengths, a branch on the direction and a bounds check per table read, took about 3.1 of 15.4 ms at 2^20 on one thread with the gathering (B64). The scalar changes alone gave 0.94x to 0.99x on one thread (B66, also seen); with AVX2 one thread takes 0.85x to 0.93x of the time at 2^19 to 2^22, the real FFT forward 0.92x from 2^21 (B66).
*   **Limit:** 4 threads gain less (0.94x to 0.99x, one 0.84x), as memory limits them; SSE2 and NEON plans keep the scalar loop. Measured on one machine (Ryzen 9 3900X).

D114: phase 1's gather stays a plain copy (rejected: software prefetch, an AVX2 copy)
-------------------------------------------------------------------------------------
*   **Decision:** phase 1 of the two-phase transform keeps gathering its strips with `copy_from_slice`, without prefetching and without a copy of its own.
*   **Why:** after D113 the gather of phase 1 was the next part to try. It has no arithmetic: each strip copies 8 or 16 values from each of up to 2^11 rows that lie 16 KB apart at 2^20, so almost every row is a new page and the copy waits for memory. Two variants were measured against `main` (B67): fetching the rows of the thread's next strip with `_mm_prefetch` while the current one is gathered took 1.00x to 1.09x of the time on one thread (1.08x to 1.09x at 2^20) and 0.88x to 1.14x on 4 threads; a copy two values at a time with AVX2 took 1.00x to 1.04x on one thread and 0.99x to 1.09x on 4. The standard library's copy is already vectorised, and fetching ahead competes with the reads already waiting.
*   **Limit:** measured on one machine (Ryzen 9 3900X). Changing the layout (wider strips, fewer pages per value) or huge pages may still help; a library cannot choose huge pages for its caller's buffers.

D115: 2^19 on two or more threads runs in strips of 16 with M = 2^9
-------------------------------------------------------------------
*   **Superseded by D150:** with the strided copies as tight loops, the C++ library's shape `(2^10, 4)` is faster again on 2 to 24 threads.
*   **Decision:** the shape of the two-phase transform at 2^19 on two or more threads is `M = 2^9`, `R = 2^10`, strips of `C = 16` (tiles of 2^13 values), instead of the C++ library's `Shape<19>` (`M = 2^10`, `C = 4`). One thread keeps `M = 2^9`, `C = 8`.
*   **Why:** B68 put the complex transform at 2^19 on 4 threads at 1.52x of the C++ OTFFT's time, unchanged since B63. Every shape of `M` from 2^8 to 2^11 and `C` from 4 to 32 was timed at 2^19 on 4 and 12 threads (scratch knobs, not kept, three runs each): `(2^9, 16)` was fastest, 1.97 ms on 4 threads against 2.44 ms, and 1.50 against 1.60 ms on 12; `(2^10, 16)` 2.00 and 1.53, `(2^9, 8)` 2.06 and 1.61, `(2^9, 32)` 2.22 and 1.61, `(2^11, 4)` 2.83 and 2.04. Wider strips read longer pieces of each row, so fewer pages per value. Unpinned threads were no faster (2.46 ms on 4 threads). With the new shape 2^19 takes 0.71x to 0.94x of its time on 2 to 24 threads, and the real FFT at 2^20, whose half plan is 2^19 on threads, 0.78x to 0.94x on 2 to 12 threads (B69).
*   **Limit:** on one thread strips of 16 were slower (4.51 ms against 4.27 ms), so the one-thread shape stays. 2^20 on threads was not changed: its runs scattered too much (3.0 to 5.0 ms for one shape) to compare shapes. The C++ library takes 1.61 ms at 2^19 on 4 threads in B68, otfft-rs now about 2.0 ms. Measured on one machine (Ryzen 9 3900X).

D116: the goal: otfft-rs as fast as the C++ OTFFT, shown by measurement
-----------------------------------------------------------------------
*   **Decision:** the project's goal is to show, by measurement, that Rust code can be as fast as C++ code: otfft-rs takes at most the time of the C++ OTFFT it is ported from, within the noise of the run, for every transform the two share, at every power-of-two length from 2^4 to 2^22 and on 1 to all threads, on x86-64 with AVX2 and on AArch64. The README states it under *Goal*.
*   **Why:** set by the project owner. It turns "port the library" into a target that can be checked, and says which work counts: speed against the C++ library on the same machine, not only against other Rust libraries.
*   **How it is judged:** only by measurements recorded in `docs/benchmarks.md` (AGENTS.md rule 9), with both libraries built for and run on the same machine and timed by the same code; a cell counts as met when otfft-rs's time is at most the C++ time or the difference is within the spread of the runs. The rules of AGENTS.md stay: no dependencies, `unsafe` only with its invariant and a test, results checked against the direct DFT sum.
*   **Limit:** one library and the machines it is measured on are evidence for this library, not a proof for Rust in general; each claim names its machine. Where it stands: B68 and B69 (x86-64, Ryzen 9 3900X, 2^19 to 2^22).

D117: `with_threads` uses threads below 2^19 where they measured faster: `ComplexFft::min_threads`
--------------------------------------------------------------------------------------------------
*   **Decision:** `ComplexFft::THREADS_MIN_LEN` goes from 2^19 to 2^16, and the new `ComplexFft::min_threads(n)` says how many threads a power of two needs before `with_threads` runs it as a two-phase transform: 6 at 2^16 and 2^17, 3 at 2^18, 2 from 2^19, none below 2^16. With fewer threads the plan stays plain. `RealFft::with_threads` follows its half plan from 2^18 (6 threads; 3 from 2^19); 2^17 stays on one thread (D118).
*   **Why:** B70 put the complex transform at 2^18 on 4 to 24 threads at 2.0x to 3.1x of the C++ OTFFT's time: otfft-rs stayed on one thread below 2^19, the C++ library did not. The two-phase transform forced onto 1 to 24 threads at 2^12 to 2^19 (scratch, three runs, ratio to the plain plan): 2^12 to 2^15 never faster (1.22x or more); 2^16 0.96x on 4 threads, 0.80x to 0.82x on 6 to 12; 2^17 1.12x on 4, 0.85x to 0.91x on 6 to 24; 2^18 0.93x on 3, down to 0.48x on 12. Eleven strip shapes per length at 2^16 to 2^18 were no better than the table's, unlike 2^19 (D115). With the rule, 2^18 takes 0.42x to 0.86x of its time from 3 threads, 2^16 and 2^17 0.68x to 0.90x from 6, the real FFT at 2^18 and 2^19 0.60x to 0.84x (B71).
*   **Limit:** the real FFT at 2^17 gained little with this rule alone (0.93x to 0.96x on 6 to 12 threads) and took 1.11x on 24 threads, in all three runs; D118 keeps it on one thread. A count between the minimum and the number of CPUs is not tuned per length, and the counts were measured on one machine (Ryzen 9 3900X, 12 cores); another CPU may need other minimums. The Profile preset now has thread rows from 2^16 (complex) and 2^18 (real, D118) for the C++ OTFFT and FFTW too, so it takes longer.

D118: the real FFT has its own shortest length on threads, 2^18: `RealFft::THREADS_MIN_LEN`, `RealFft::min_threads`
-------------------------------------------------------------------------------------------------------------------
*   **Decision:** `RealFft::with_threads(t)` with two or more threads runs on threads only from `RealFft::THREADS_MIN_LEN` = 2^18, with `RealFft::min_threads(n)` = `ComplexFft::min_threads(n / 2)` threads or more (6 at 2^18, 3 at 2^19, 2 from 2^20). Below that, 2^17 included, it keeps the plain plan, although the half plan of 2^16 alone would take threads under D117. One thread still follows the half plan (`ComplexFft::with_threads(1)`). The benchmark app's real thread rows start at 2^18.
*   **Why:** with D117 alone the real FFT of 2^17 took 0.93x to 0.96x of its time on 6 to 12 threads and 1.11x on 24, in all three runs (B71): its half plan of 2^16 gains least, and the split steps on 24 threads cost more than they save. A rule of its own keeps the real FFT where threads paid: 0.74x to 0.84x at 2^18 from 6 threads and 0.60x to 0.84x at 2^19 from 3 (B71).
*   **Limit:** the real FFT at 2^17 gives up the 4% to 7% it gained on 6 to 12 threads. Measured on one machine (Ryzen 9 3900X).

D119: AVX2 stages for short lengths: radix-8 first stage as a plain loop with its own table, twiddle-free last stages; `Dif8` the default at 2^6 and 2^9
-----------------------------------------------------------------------------------------------------------------------------------------------------
*   **Decision:** with AVX2, (1) the last stage of a radix-8 or radix-16 run (`n = 8` or `16`, stride 2 or more) is `avx2::radix8_last` / `radix16_last`: the 8- or 16-point DFT straight from memory, without the twiddle table and the multiplications by 1; (2) the first radix-8 stage (stride 1, `n` the plan's length) is `avx2::radix8_first`, a plain loop over pairs of butterflies without tiles or arrays of vectors; (3) a `Dif8` plan from 16 to 2^16 keeps the twiddle factors of that first stage in `first8`, `exp(-2 pi i r t / n)` at `(r - 1) n / 8 + t`, so one 256-bit load gives those of `t` and `t + 1` (7/8 of the length; above 2^16 the stage builds them from the plan's table as before); (4) `Kernel::default_for_isa` gives `Dif8` with AVX2 at 2^6 and 2^9. The arithmetic is that of the stages, so the scalar bits are kept.
*   **Why:** B70 put the complex transform at 2^6 and 2^7 at about 2x the C++ OTFFT's time on one thread. `perf` at 2^6: the last radix-8 stage alone took 41% of the `Dif8` time (its working arrays on the stack, a twiddle load and multiplication per output although every factor is 1), and the first stage built each factor from two scalar loads, an insert, two shuffles and a sign flip. A build with the factors loaded once outside the loops (wrong results, an upper bound for any table) took 92 ns at 2^6 for `Dif8` against 61 for the C++ library, so a table alone could not close the gap; the stage code had to change too. With all four, the default plan at 2^6 takes 0.66x of its time and 1.26x to 1.30x of the C++ time (was 1.90x to 1.96x), at 2^9 0.89x to 0.91x and 1.42x to 1.44x (was 1.56x to 1.62x), the real FFT at 2^7 and 2^10 0.74x to 0.95x (B72).
*   **Limit:** 2^7 stays at 1.68x to 1.83x of the C++ time: the C++ library uses `Dif16` there, and our radix-16 first stage has no AVX2 form for stride 1 yet. `Dif8` at 2^7, 2^8 and 2^10 is still slower than `Dif4`, so the default stays there. SSE2, NEON and scalar plans are unchanged. Measured on one machine (Ryzen 9 3900X).

D120: AVX2 radix-16 first stage with its table, both radix-16 stages in two halves; `Dif16` the default at 2^7
-------------------------------------------------------------------------------------------------------------
*   **Decision:** with AVX2, (1) the first radix-16 stage (stride 1, `n` the plan's length, at least 32) is `avx2::radix16_first`, a plain loop over pairs of butterflies as `radix8_first` (D119), each output stored as two 128-bit halves; (2) the plan's table of the first stage (now `first`, D119) is filled for `Dif16` plans with AVX2 from 32 to 2^16 too, `exp(-2 pi i r t / n)` at `(r - 1) n / 16 + t` (15/16 of the length); above 2^16 the stage builds the factors from the plan's table; (3) `radix16_first` and `radix16_last` do the even outputs, then the odd ones, the odd half reading its inputs again through `std::hint::black_box` of the source pointer, so that eight vectors are alive at a time and not sixteen; (4) `Kernel::default_for_isa` gives `Dif16` with AVX2 at 2^7. The arithmetic is that of the stages, so the scalar bits are kept.
*   **Why:** after D119, 2^7 still took 1.75x to 1.84x of the C++ OTFFT's time, which uses `Dif16` there; our `Dif16` ran its first stage in SSE2 (the AVX2 radix-16 stage needs stride 2 or more) and took 645 ns against 250 for `Dif4`. With the first stage alone it took 227 to 235 ns; `perf` showed 181 of the 536 instructions of the first stage on the stack, as all sixteen inputs were kept alive, and the halves brought 2^7 to about 195 ns and 2^8 from about 600 to about 410 ns. The default plan at 2^7 takes 0.77x to 0.78x of its time and 1.34x to 1.44x of the C++ time (was 1.75x to 1.84x), the real FFT at 2^8 0.85x to 0.86x (B73).
*   **Limit:** `Dif16` at 2^8 (about 410 ns) stays slower than `Dif4` (about 385), so the default stays there; the middle radix-16 stage (`radix16_stage` with stride 2 or more) still has its working arrays on the stack, which makes `Dif16` slow from 2^11 (13 µs against 5 µs for `Dif4`). SSE2, NEON and scalar plans are unchanged. Measured on one machine (Ryzen 9 3900X).

D121: the real inverse writes its output by a plain copy, and a plan on one thread runs its split pieces without job slots
-------------------------------------------------------------------------------------------------------------------------
*   **Decision:** the last step of `RealFft::process_inv`, which wrote `y[2j] = lo[j].re` and `y[2j + 1] = lo[j].im`, copies the values of `lo` as `f64` into `y` (`copy_from_slice`, through a view of `lo` as `2 m` `f64`: `Complex` is `repr(C)` with two `f64`). `on_threads`, which ran the split pieces of the inverse in slots of `Mutex<Option<_>>` allocated on every call, runs the pieces in order without slots when the half plan has one thread.
*   **Why:** at 2^5 to 2^10 the split steps of the real FFT took about twice the C++ OTFFT's time and about half of ours (a scratch measurement against the half-length transform alone); `perf` at 2^8 showed the slots' allocation twice per inverse call and the element copy at 5% of it. With both, the inverse takes 0.54x of its time at 2^5, 0.69x to 0.72x at 2^6 and 2^7, 0.88x to 0.95x from 2^8 to 2^12, and 1.08x to 1.32x of the C++ time (was 1.36x to 2.02x) (B74).
*   **Limit:** the forward transform is unchanged: its split takes about twice the C++ library's (the AVX2 loop at 2^8 takes about 1.7x what its instructions suggest, and `n <= 32` uses the scalar split), which is the next step. Measured on one machine (Ryzen 9 3900X).

D122: the forward split of the real FFT with one product per pair, as the C++ OTFFT
-----------------------------------------------------------------------------------
*   **Decision:** the forward split, scalar (`split_fwd_bins`) and AVX2 (`real_split_fwd_pairs`), computes for each pair of bins `k`, `m - k` one complex product `c = u[k] (a - b)`, with `a = Z[k]`, `b = conj(Z[m - k])` and `u[k] = (1 + i w^k) / 2` (`w = exp(-2 pi i / N)`), and gives `X[k] = a - c` and `X[m - k] = conj(b + c)`; at `k = 0` this is `x + y` and `x - y`. The plan keeps `u` for `k` in `0..=n/4` (a new field of `RealFft`, built in `from_half`). The bins are multiplied by the scale only when it is not 1. The inverse split is unchanged.
*   **Why:** the split was about twice the C++ library's (B74), and computed both bins of a pair separately: two complex products by the twiddle factors, two loads of them, one reversed, and a multiplication by 0.5 and by the scale even for `Scale::None`. The C++ OTFFT (`splitPair` in `otfft_algo.cpp`) does one product per pair with such a table. With it the forward transform takes 0.73x of its time at 2^5, 0.85x to 0.93x from 2^6 to 2^11, 0.95x at 2^12, and 1.35x to 1.54x of the C++ time (was 1.47x to 1.85x) (B75).
*   **Change of results:** the last bits of the forward real FFT change (another order of operations); they still match the direct sum within the tests' bounds, and `Isa::Sse2` and `Isa::Avx2` still give the bits of the scalar split (RFFT-9).
*   **Cost:** `n/4 + 1` complex values more per plan (an eighth of the input's size in bytes, besides `twiddle`).
*   **Limit:** the forward transform still takes 1.35x to 1.54x of the C++ time: at 2^5 the glue around the register transform (the copy into it) and from 2^6 the half-length complex transform. Measured on one machine (Ryzen 9 3900X).

D123: the AVX2 middle radix-8 stage in the C++ OTFFT's loop order
-----------------------------------------------------------------
*   **Decision:** `avx2::radix8_mid` runs the radix-8 stages with stride `s >= 4` (every stage of a `Dif8` plan but the first and the last): for each `p` it loads its eight twiddle factors once, then runs the pairs `q`, `q + 1` in a plain loop with `dft8`, the arithmetic of `radix8_stage`, so the results keep the scalar bits. `radix8_stage` keeps the strides 1 and 2. It replaces tiles of eight butterflies through arrays of vectors on the stack, with a scalar load of a twiddle factor for every output.
*   **Why:** the C++ OTFFT picks `Dif8` with one thread at 2^8, 2^9, 2^13 to 2^15 and 2^17 (`ALGORITHM_SERIAL`), and its `Dif8` took 17.6, 36 and 78 µs at 2^13 to 2^15 against 37, 75 and 261 µs for ours (a scratch run), while our `Dif4` took 25, 52 and 112 µs. `perf` put 48% to 58% of our `Dif8` in the middle stage from 2^10 up. With the new stage the default plan at 2^9 takes 0.90x to 0.91x of its time and the real FFT at 2^10 0.93x to 0.95x (B76); `Dif8` at 2^10 is now as fast as `Dif4`.
*   **Tried and left out:** reading and writing whole cache lines (four values per stream and step) in the first, middle and last radix-8 stages: no gain, and in the middle stage more spills. Moving the work buffer by 64 to 2048 bytes from a multiple of 4 KB: up to 0.8x for `Dif8` from 2^11, not done (done since in D124). The first-stage table (D119) above 2^10: `Dif8` was about 0.9x of its time without it from 2^11, but `Dif8` is not the default there, so it stays.
*   **Limit:** from 2^11 our `Dif8` is still 1.2x to 2x slower than our `Dif4` and about 2x the C++ library's `Dif8`; its stages run at about half the instructions per cycle of `Dif4`, and the cause is not found. Measured on one machine (Ryzen 9 3900X).

D124: the work space of `process` starts off the data's 4 KB grid
-----------------------------------------------------------------
*   **Decision:** from `ComplexFft::SCRATCH_PAD_MIN` (2048) values, `scratch_len()` of a plan that is not Bluestein is `len() + SCRATCH_PAD` (64 values, 1 KB). `process` and `process_from` take, of such a buffer, the `len()` values that start 512 to 3584 bytes (modulo 4096) after the data (`work_offset`: no move if the buffer already lies there, else the fewest values that move it to 512). A scratch buffer of exactly `len()` values is still accepted and used as it is, so existing callers, and the real FFT, which gives its half plan the upper half of its output, keep working without allocating.
*   **Why:** a stage whose rows lie a multiple of 4 KB apart, when the data and the work space start on the same 4 KB grid (as two large allocations do), has loads that share the low 12 address bits with the stores just before them, and waits on them (4K aliasing). Timed stage by stage, the `Dif8` stage with stride 512 took 28.3 µs at 2^14 and 10.0 µs with the work space moved by 512 bytes, the last stage at 2^15 38 µs and 13 µs. With the change the default plan takes 0.83x to 0.93x of its time from 2^11 (both directions) and 0.97x to 1.04x of the C++ time at 2^12, 2^16 and 2^17; `Dif8` 0.40x to 0.82x, `Dif16` 0.38x to 0.94x, `Dit8` 0.42x to 0.89x (B77). A move by 64 bytes was not enough (sometimes slower), so the window starts at 512 bytes.
*   **Compatibility:** the C++ library allocates its own work space, so the C++ API has nothing to match. `scratch_len()` grows by 64 values from 2048; a caller who sized the buffer with `scratch_len()` gets the placement, one who passes `len()` values gets the old behaviour. `Error::WrongBufferLength` names `scratch_len()`.
*   **Limit:** the real FFT's half plan still runs in the upper half of the output, so it does not get the placement. At 1024 values the extra values measured no gain, so they start at 2048. `Dif8` is now faster than `Dif4` at 2^11 and 2^17; the default class is not changed here. Measured on one machine (Ryzen 9 3900X).

D125: rejected: a padded work space for the real FFT's half plan, and `Dif8` as the default at 2^11 and 2^17
------------------------------------------------------------------------------------------------------------
*   **Tried:** (1) the half plan of `RealFft` got a padded scratch buffer of its own (a scratch probe: a thread-local buffer of `scratch_len()` values, placed off the data's 4 KB grid as D124 does), instead of working in the upper half of the output, which lies exactly `n/2` values after the data. (2) `Kernel::default_for_isa` gave `Dif8` with AVX2 at 2^11 and 2^17, where B77 had measured it faster than `Dif4` with a padded scratch buffer.
*   **Result:** (1) the real FFT took 0.95x to 1.04x of its time from 2^11 to 2^18 in both directions, and 1.19x to 1.23x at 2^19 (B78): its half plans use `Dif4`, whose tiled stages do not suffer from 4K aliasing, and the extra buffer only adds to the memory traffic. (2) The complex transform at 2^11 took 0.91x to 0.92x of its time, but 2^17 1.02x to 1.04x, and every path that runs the plan without the extra values got slower: the real FFT forward at 2^12 1.30x and at 2^18 1.64x to 1.71x (their half plans work in the output), the two-phase transform at 2^20 and 2^21 1.06x to 1.17x (its tiles of 2^11 have buffers of exactly their length) (B78).
*   **Decision:** neither is done. The real FFT keeps working in its output, and the default stays `Dif4` at 2^11 and 2^17. `Dif8` from 2^11 is fast only with its work space off the 4 KB grid (D124); a default class used by those paths has to be fast without it. Measured on one machine (Ryzen 9 3900X).

D126: the C++ OTFFT can be timed with a named backend, not only `AUTO`
----------------------------------------------------------------------
*   **Decision:** the loader (`bench-core/src/cpp.rs`) has `Backend` (the values of `otfft_c_backend` in `otfft_c.h`, ABI 1), `Cpp::backend_available` (`otfft_c_backend_available`) and `Cpp::with_backend`, which makes every later plan of that `Cpp` ask for the backend. `otfft-bench run` takes `--cpp-backend NAME`, and the window has a *Backend* choice in its C++ row. The profile records the backend asked for as `settings.cpp_backend`; each row's `isa` stays the backend the plan really used. `AUTO` stays the default, so runs without the option are unchanged. A backend the library cannot run on the CPU is refused when it is chosen, not plan by plan, so a run cannot lose its C++ rows without a word. Spec UI-7, UI-10, UI-20, UI-22. Issue #132.
*   **Why:** the C++ library has had an AVX-512 backend since `v11.6.0-rc3`, and from `rc4` (C++ D93, read in its repository on 2026-12-19) `AUTO` picks it first on a CPU that can run it. So on such a CPU the `otfft-cpp` rows of a run with `rc4` are AVX-512 rows, and only a named backend gives the AVX2 rows that D116 compares against, and the AVX-512 rows that tell whether PLN-8 is worth doing. The first such CPU at hand is the Core i7-1165G7 (Tiger Lake-U); the C++ project measured its AVX-512 backend there at a median 0.93 of its AVX2 time on one thread (C++ D93), which this repository has not measured yet.
*   **Rejected:** a backend argument on each plan function (every caller in `run.rs` would change, for one setting per run); a backend column in the CSV (the `isa` column already names the backend each row used); keeping AVX-512 out of the comparison (D79's "AVX-512 is opt-in there" no longer holds from `rc4`).
*   **Correction to D79:** it says `AUTO` never picks AVX-512 and that AVX-512 is opt-in in the C++ library; that holds up to `rc3` only.
*   **Limit:** one backend per run; comparing two needs two runs. Changing the backend in the window loads the library again (`with_backend` takes the `Cpp`, which the window shares in an `Arc`). Run against local builds of the C++ library only, not yet against the `rc4` release artefact. What otfft-rs is compared against from now on (C++ AVX2 or `AUTO`) is left to a later entry, after the measurement on an AVX-512 machine (#132): D127.

D127: otfft-rs is compared with the C++ OTFFT's AVX2 backend; no AVX-512 port planned yet
-----------------------------------------------------------------------------------------
*   **Decision:** on x86-64 the goal of D116 is judged against the C++ library's AVX2 backend, named with `--cpp-backend avx2` (D126), not against `AUTO`, which from `v11.6.0-rc4` picks AVX-512 on a CPU that can run it (C++ D93). On a CPU with AVX-512, rows of `AUTO` (or `avx512`) may be recorded next to them, for information; they do not decide whether the goal is met. A Rust AVX-512 port (PLN-8) is not planned now: it is looked at again once otfft-rs's default plan is within the goal against C++ AVX2 on an AVX-512 machine. The README states the backend under *Goal*.
*   **Why:** otfft-rs has AVX2 and no AVX-512 code, and D116 states the goal for x86-64 with AVX2; comparing with `AUTO` would measure a different instruction set on some machines and the same on others (none of the Ryzen 9 3900X, the Core Ultra 7 268V has AVX-512), so one goal would mean two things. B79 (Core i7-1165G7) put the C++ AVX-512 backend at 0.72x to 0.82x of its AVX2 time for complex 2^18 to 2^22 on one thread, and faster or even at every case measured, so the gain is real; but otfft-rs's default plan took 1.2x to 2.8x of the C++ AVX2 time there, and the fastest otfft-rs row of any class 0.90x to 1.67x. Most of that gap has cheaper causes than a new instruction set: the default plan does not use FMA (`detect()` never chooses `Avx2Fma`, D24; FMA alone took 0.60x to 0.75x of the time from 2^17), and the class table was measured on the Ryzen 9 3900X only. (Corrected in D128: the 0.60x to 0.75x was mostly the one-thread two-phase transform of `new`, which loses on that machine, D129; FMA alone gives 0.96x to 1.02x from 2^16, B81.)
*   **Rejected:** comparing with `AUTO` (the fastest C++ on each machine; the goal would then change with the CPU, and on AVX-512 machines could not be met without a port); planning the AVX-512 port now (the gain of B79 is smaller than the gap that FMA and the class table leave, and a port is a new `Isa` with `unsafe` kernels, AGENTS.md rule 4).
*   **Limit:** one AVX-512 machine measured (B79). Whether `detect()` should choose `Avx2Fma` where it pays, which D24 rejected for the bits of the result, and a class table for a second machine are left to their own entries. (`detect()` and FMA: D128; an opt-in by tuning file: D130.) Issue #132.
*   **Superseded in part** by D153 and D154: the AVX-512 port was started on request, before the goal is met against C++ AVX2 on an AVX-512 machine. And by D155: `detect()` chooses `Avx512`, so on a CPU with AVX-512 the goal is judged against the C++ AVX-512 backend; on other CPUs against its AVX2 backend, as here.


D128: `detect()` keeps `Avx2`; B79's FMA gain was the one-thread two-phase transform (D24 confirmed)
---------------------------------------------------------------------------------------------------
*   **Decision:** D24 stands: `Isa::detect()` returns `Avx2`, not `Avx2Fma`, so `new` and `with_kernel` give the bits of the scalar stages of their class. Correction to B79 and D127: their "FMA alone, 0.60x to 0.75x of the time from 2^17" compared `ComplexFft::new` on `avx2` with `ComplexFft::with_isa(n, Avx2Fma)`, which are different plans from 2^19 (`new` runs the one-thread two-phase transform there, `SERIAL_TWO_PHASE_LEN`), and single profile rows below that (B80). Timed as the same plan in one process, FMA takes 0.91x to 0.99x of the time of the fastest class up to 2^10 and 0.99x to 1.01x from 2^16 (complex; real alike), and the default class on `Avx2Fma` 0.97x to 1.01x of the default plain plan from 2^16 (B81); on the Ryzen 9 3900X 0.91x to 1.01x (B16).
*   **Why:** a gain of up to about 10% at short lengths and none at long ones does not pay for a default whose bits depend on the CPU, nor for the changes it needs: the mixed-radix plans (`other_length` maps every set but `Avx2` and `Sse2` to `Scalar`), the mixed two-phase transform (`two_mixed` tests `detect() == Avx2`) and tuning tables keyed `avx2` would lose their AVX2 paths without a word, and the tests of `tests/two_mixed.rs` would skip. The gap that B79 put on FMA is the one-thread two-phase transform, which loses on that machine (D129).
*   **Rejected:** `detect()` returning `Avx2Fma` (above; it stays possible as its own decision if a machine shows a clear gain at the default plan); FMA in `Avx2` (D24). A caller who wants FMA asks for it: `with_kernel_isa`, `with_isa`, or a tuning table with `avx2fma` entries (D130).
*   **Limit:** two machines (Ryzen 9 3900X in one criterion run, B16; Core i7-1165G7, B81). From 2^11 to 2^15 the i7 data swing both ways (0.60x to 1.67x per class), likely buffer placement, so FMA there is not known to better than that.


D129: measured: the one-thread two-phase transform loses on the Core i7-1165G7; the range stays (no code change)
---------------------------------------------------------------------------------------------------------------
*   **Measured (B81):** `ComplexFft::new` at 2^19 to 2^22, the two-phase transform on one thread (`SERIAL_TWO_PHASE_LEN`, D50, D57), takes 1.30x to 1.61x of the time of the same plan with `with_threads(0)` on a Core i7-1165G7, in every one of seven rounds; the real FFT, whose half plan gets it from 2^20, 1.19x to 1.50x. On the Ryzen 9 3900X it took 0.75x to 0.85x (B32, B41), and later entries made it faster there (D111 to D113).
*   **Decision:** `SERIAL_TWO_PHASE_LEN` stays `2^19..=2^22`: one machine gains and one loses, and with one point on each side there is no rule (cache sizes, the tile shapes of D57, the non-temporal stores of D112) to tell them apart. The finding goes into the spec (CFFT-18) and the README, so the default is not read as fast everywhere.
*   **Rejected:** dropping the one-thread two-phase transform from `new` (the Ryzen loses 1.17x to 1.33x, B32); a range per CPU model (a table nobody could keep up to date).
*   **Open:** why it loses on the i7 (a grid of the tile shape `M`, `C` there, as B41 did at 2^19 on the Ryzen, is the first step); a choice per machine, as a tuning entry for the one-thread two-phase transform (D50's Not done) or a check when the plan is made. A caller who wants the plain plan gets it with `with_threads(0)`.


D130: `with_tuning` uses `avx2fma` entries where the CPU has FMA
----------------------------------------------------------------
*   **What:** `ComplexFft::with_tuning(n, &tuning)` plans a power of two with the table's entry for `n` on `Isa::detect()`; where there is none and the CPU has AVX2 and FMA, with its `avx2fma` entry for `n` and `Isa::Avx2Fma`; else with the default class on `Isa::detect()` (TUN-4). `ffttune --isa avx2fma` already writes such a table.
*   **Why:** D24 left FMA to "a CPU or a length where it pays", through README step 8, but `with_tuning` read only the entries of `detect()`, which never returns `Avx2Fma`, so an `avx2fma` entry was never used and `with_kernel_isa` was the only way in. Since D128 keeps the default, the tuning file is where a machine opts in.
*   **Order:** the entry of the detected set comes first, so a table that works today gives the same plans; an `avx2fma` entry fills only the lengths that the detected set has no entry for. A table from one `ffttune --isa avx2fma` run has only `avx2fma` entries and gets FMA at every length it lists.
*   **Rejected:** `avx2fma` before the detected set (a table holding both would switch existing lengths to FMA without the writer choosing it per length); entries of every set the CPU has, such as `neon` or `sse2` on a CPU with AVX2 (no measurement where they pay; D34, D40 keep them out of `detect()`).
*   **Limit:** the complex transform only; `RealFft`, `RealDct`, mixed radix and Bluestein have no tuning table (TUN-6). A plan from `with_tuning` stays plain (no one-thread two-phase transform, CFFT-18), as before.

D131: the Windows power mode is recorded beside the power plan
--------------------------------------------------------------
*   **Context:** D91 records the Windows power plan by name. On Windows 11 the plan stays *Balanced*; the *Power mode* of Settings (*Best power efficiency*, *Balanced*, *Best performance*) is an overlay on the plan, and it is the one that changes speed: on the Core i7-1165G7 *Balanced* mode made 4-thread runs 2.6x to 3.3x slower than *Best performance* (#132). The window showed "power plan Balanced" while the mode was *Best performance*, and it gave no warning for *Best power efficiency*.
*   **Decision:** on Windows `power::read` also reads `PowerGetEffectiveOverlayScheme` and adds `power mode NAME` to the plan text. The name comes from the fixed identifier (`windows_power_mode`), not from Windows, so it is the same in every language; an unknown identifier is shown as it is. *Best power efficiency* and *Better battery* (the Windows 10 name) count as saving and give the warning; *Balanced* does not, as the default, like the Linux `powersave` governor in D91. The function is in `powrprof.dll` from Windows 10 1709 but not in the SDK's import library, so it is looked up with `GetProcAddress`; where it is missing the mode is left out.
*   **Limit:** *Balanced* mode is not warned about although it slowed thread runs on one notebook; a desktop (the Ryzen of B70) was not measured in the two modes. `PowerGetEffectiveOverlayScheme` is not documented by Microsoft; its identifiers are those that Settings writes.

D132: the window loads the newest downloaded C++ library as it opens
--------------------------------------------------------------------
*   **Context:** *Get C++ OTFFT...* stores the library in `<data folder>/cpp/<tag>/` (D80), but the window started with the C++ row *Not loaded* every time, so a downloaded library had to be chosen again with *Choose file...* after each start. FFTW was already looked for as the window opens, the downloaded copy first (UI-23).
*   **Decision:** as the window opens, `fetch::downloaded` lists the folders of `<data folder>/cpp/` that hold this system's library (`otfft_c.dll`, `libotfft_c.so`, `libotfft_c.dylib`), newest release first by the tag: the numbers, then a release before its pre-releases, then the pre-release's number; a folder whose name is no version comes last. The first that loads (ABI check included, UI-22) is used, with the backend `auto`. Without one the row stays *Not loaded*. The command line is unchanged: it takes a library only from `--cpp-lib`, so a run's comparison does not depend on what was downloaded.
*   **Rejected:** remembering the last library chosen in the settings file (D104): it would also cover *Choose file...*, but a file outside the data folder can change or go away between starts, and the downloaded copy is the one checked against the manifest. Can be added later beside this.

D133: the results table marks the fastest and the slowest library of each length
----------------------------------------------------------------------------------
*   **Context:** the table of UI-6 gives each library's time and its ratio to otfft-rs, but with four libraries the fastest and the slowest of a length had to be found by reading every column.
*   **Decision:** in the table of times (one thread), the fastest correct time of a row is bold and the slowest is dimmed (egui's strong and weak text), each with a hover text, and a line under the table explains the two. Equal times share a mark; a row with fewer than two correct times, or with all of them equal, has no mark. The ratio columns, the class column and the other tables are unchanged.
*   **Why this form:** D88 keeps the library colours for libraries and the status colours for states, and asks for no colour alone, so the mark is the weight of the text with words beside it (the hover and the line), not a new colour or a background.
*   **Rejected:** a mark on the ratios (they compare with otfft-rs only, not across the row); an icon beside the time (the warning icon of a noisy time sits there already).

D134: the *vs otfft-rs* columns of the results table can be hidden
--------------------------------------------------------------------
*   **Context:** with four libraries the table of UI-6 has seven columns after *N*, three of them ratios to otfft-rs; with the marks of D133 the fastest and the slowest of a row can be read from the times alone, and the ratios make the table wide.
*   **Decision:** a check box *vs otfft-rs columns* beside *Lines*/*Bars* shows or hides the ratio columns of the table of times; they are shown by default, as before. The choice lasts while the window is open, like the other view choices (*Lines*/*Bars*, a line for each class), and is not stored in the settings file. The chart, the *Bars* view (which shows the same ratios) and the other tables are unchanged.


D135: the rows of the first-stage table are padded, so that they do not share a set of the L1 cache
---------------------------------------------------------------------------------------------------
*   **Decision:** the table of the AVX2 first radix-8 and radix-16 stage (`first`, D119, D120) puts row `r` (`r` in `1..R`) at `(r - 1) * (n / R + FIRST_PAD)`, with `FIRST_PAD` = 8 values (128 bytes), not at `(r - 1) * n / R`. The pad is never read. `radix8_first` and `radix16_first` take the row length from the table's length (`table.len() / (R - 1)`). Spec CFFT-12.
*   **Why:** `perf` put 34% of `Dif8` at 2^15 in its first stage, about twice a middle stage, waiting on loads (B83). From `n / R = 256` the stage's `R` input streams and its `R - 1` table rows each lie a multiple of 4 KB apart; with the data on a page boundary (or 16 bytes after it, as a large `Vec`) and the table too, up to 15 streams fall into one set of the 8-way L1 cache and evict each other. Moving the data inside its page showed it (0.81x to 0.86x at 2^14 and 2^15), but the data's place is the caller's; the table's is ours. With the pad, `Dif8` takes 0.79x to 0.87x and `Dif16` 0.77x to 0.88x of its time at 2^14 to 2^16 (B83).
*   **Cost:** `(R - 1) * 8` complex values more per plan that has the table (at most 1.9 KB).
*   **Limit:** the `R` input streams of the first stage still share a set when the data lies on the 4 KB grid; the C++ OTFFT, whose table has the same layout (`init_Wt`), has the same streams. The default plans use the table only where its rows are shorter than 4 KB (2^6, 2^7 and 2^9), so they do not change; the gain is for `Dif8` and `Dif16` chosen by the caller or by a tuning table, and is a step towards `Dif8` as a default from 2^11 (D123, D125). `Dif8` is still slower than `Dif4` at 2^14 to 2^16 (B83). Measured on one machine (Ryzen 9 3900X).

D136: the last stage of a `Dif` class runs in place in the data, not into the work space and back
-------------------------------------------------------------------------------------------------
*   **Decision:** in `stockham_pow2`, when the stage about to run is the last one and the data is in `x` (an odd number of stages, and not the first stage of `process_from`), the stage runs in place in `x` where it has such a form: the radix-2 stage (`radix2_in_place`, every instruction set) and with AVX2 the radix-4 and radix-8 last stages for `s >= 2` (`avx2::radix4_last_in_place`, `radix8_last_in_place`, which share their loop with the out-of-place forms through a raw-pointer function). The `copy_from_slice` from the work space back into the data is then not needed. The other last stages (the radix-16 one; radix 4 and 8 with SSE2, NEON and scalar) keep the copy. Spec CFFT-21.
*   **Why:** `perf` put 9% of `Dif8` at 2^15 in the copy (B83); the C++ OTFFT has none: its last stage (`fwdend<8, s, eo>`) reads from whichever buffer holds the data and writes into `x`. A last stage reads, for each `q`, the values `q + j s` and writes the same indices, so it can work in place once each group has loaded all its inputs before it stores. With it the classes take 0.73x to 0.94x of their time where the stage count is odd, and the default plan 0.81x to 0.92x at 2^9, 2^10, 2^13 and 2^14 (B84).
*   **Unsafe:** the in-place forms pass one pointer as both source and destination to the loop; the invariant (each group loads all its inputs before it stores, to the same indices) is stated at the raw function, and `the_last_stage_in_place_keeps_the_scalar_bits` runs the path (AGENTS.md rule 4).
*   **Rejected:** an in-place radix-16 last stage: its odd half reads the inputs again after the even half has stored (D120), so it would read outputs; it would need the sixteen inputs alive at once, which D120 split to avoid spills.
*   **Limit:** SSE2, NEON and scalar plans keep the copy at radix 4 and 8 (no measurement there). Measured on one machine (Ryzen 9 3900X).

D137: the AVX2 middle radix-8 stage takes four butterflies per step and stores each output stream's two vectors together
-------------------------------------------------------------------------------------------------------------------------
*   **Decision:** `avx2::radix8_mid` (stride `s >= 4`, D123) runs the butterflies `q` to `q + 3` per step, as two 8-point DFTs, and for each output `rr` stores the two vectors (`q + s rr` and `q + 2 + s rr`, one cache line) one after the other, in the C++ OTFFT's order (`fwdcore<n, s>`, four values per stream). Before, each step did `q`, `q + 1` and stored eight half lines, and the next step the other halves. The arithmetic is unchanged, so the result keeps the scalar bits (`every_isa_matches_the_direct_sum_and_the_scalar_bits`).
*   **Why:** timed alone (B85), our stage took 1.10x to 1.28x of the C++ stage's time, and 1.50x to 1.56x at stride 512 when the work space starts right after the data, where the C++ stage was not slowed. The cause is not known: it is not the store-to-load interlock that 4K aliasing (D124) would show, since `perf stat -e ls_bad_status2.stli_other` counts more of them in the new order (64 million against 37 million in one run of the three stages at that placement; the C++ stage 56 million), not fewer (B85). With the change the stride-512 stage takes 1.05x to 1.11x of the C++ time and `Dif8` with its work space on the data's grid 0.88x to 0.91x of its time from 2^13.
*   **Tried and left out** (each timed against `main` with the probe of B83 or alone, not kept): a twiddle table with the factors of a butterfly group side by side (the C++ `W[N + 8 j + k]`; 0.98x to 1.02x); the input streams addressed from two bases and strides (the compiler keeps one pointer per stream either way; no change); each twiddle factor as one vector split at each product, as the C++ stage (no change); unrolling by two in the old store order (100 to 107 µs against 100 to 102 at 2^15). FMA, which the C++ AVX2 backend uses (`-mfma`), does not explain the gap: the C++ stage takes the same time without it, and our `Avx2Fma` `Dif8` 0.98x to 1.00x of the `Avx2` time (B85).
*   **Limit:** why the order helps is not known (above); the stride-8 stage still takes 1.17x to 1.21x of the C++ stage's time, cause not found; with the work space off the grid the whole transform does not change. `Dif8` stays slower than `Dif4` at 2^13, 2^14, 2^16 and 2^17, so the default class does not change. Measured on one machine (Ryzen 9 3900X).

D138: `new(64)` and `new(128)` with AVX2 run the two stages of their class in one function
-----------------------------------------------------------------------------------------
*   **Decision:** a plan from `ComplexFft::new` with `Isa::Avx2` or `Avx2Fma` for 64 (class `Dif8`, D119) or 128 (class `Dif16`, D120) runs `avx2::dif8_64` or `avx2::dif16_128` (the `small_simd` path of D58): the plan's first stage with its table (`first`) from `x` into an uninitialised work array of the length on the stack, then the last radix-8 stage back into `x`, every length a constant. The loops are those of the stages (`radix8_first_table_raw`, `radix16_first_raw`, `radix8_last_raw`, now shared by the stages and these functions), so the result has the bits of the `with_kernel_isa` plan of the class (`new_64_and_128_keep_the_bits_of_their_class`). `radix16_first_raw` takes its length as a type, `Len` (`usize` or `Fixed<N>`), so that it is also compiled with the length as a constant. Spec CFFT-17. The scratch buffer is left unused, as for 16 and 32.
*   **Why:** after D119 and D120, 2^6 and 2^7 still took 1.21x to 1.26x and 1.24x to 1.48x of the C++ OTFFT's time (B84), with about 1.5 times its instructions per call: at these lengths each stage's loop runs four times, and the stages' set-up, the driver and the work space cost about a third of the call; the C++ library's stages are templates with constant lengths. With the change 64 takes 0.80x and 128 0.72x of its time, and 0.96x to 0.99x and 1.01x to 1.19x of the C++ time (B86).
*   **Rejected:** the register transform of D58 for these lengths (D58: 32 to 64 vectors alive, through the stack, slower than the stages); `#[inline(always)]` on the radix-16 loop (not allowed with `#[target_feature]`; the `Len` type does the same); constant lengths for the radix-8 loops of `dif8_64` (no change, B86).
*   **Limit:** only `new` (as D58); SSE2, NEON and scalar plans keep the stages. 128 is still up to 1.19x of the C++ time. Measured on one machine (Ryzen 9 3900X).

D139: the real forward split takes the scale as a constant, and the one-function transforms read the input directly
-------------------------------------------------------------------------------------------------------------------
*   **Decision:** (1) `avx2::real_split_fwd_pairs` has a const parameter `SCALED`, chosen by the caller from `f != 1.0`, and computes its loop bound once (`stop`), so the loop has neither the products by the scale nor the branch when there is none, and no compound condition. (2) `ComplexFft::process_from` (the real FFT's half plan, D56) passes its source to `avx2::dif8_64` and `dif16_128` (D138), whose first stage reads it, instead of copying it into the data first; `process` passes none, and they read the data. The arithmetic is unchanged, so the bits are those of the plan of the same class (`new_reads_its_input_directly_and_keeps_the_bits_of_its_class` in `tests/real.rs`; RFFT-9 for the scaled split).
*   **Why:** at 2^8 the real forward transform took about 1.5 times the C++ OTFFT's time and 1.4 times its instructions (B87): our split ran about 40 instructions per pair against the same formula as the C++ `splitPair`, which is a template in `SCALE`, and 8% of the time was a `memmove` of the input, which the C++ `fwd0From` avoids by reading it in the first stage. With both the real forward transform takes 0.82x to 0.95x of its time from 2^6 to 2^13, and 1.19x to 1.31x of the C++ time from 2^7 to 2^12 (B87).
*   **Unsafe:** the source of `dif8_64` and `dif16_128` is an `Option<*const Complex>`: given, it does not overlap `x` (a shared slice beside `&mut x`); absent, the functions derive it from `x` themselves, so no pointer of a shared borrow of `x` outlives a mutable one.
*   **Limit:** the register transforms of 16 and 32 (D58) still copy first, as they read the input twice. The split is still the larger part of the gap from 2^7; the inverse is unchanged. Measured on one machine (Ryzen 9 3900X).


D140: the radix-2 last stage with AVX2
--------------------------------------
*   **Decision:** `ComplexFft::radix2` and `radix2_in_place` (D136) call `avx2::radix2_last` and `radix2_last_in_place` when the plan has `Isa::Avx2` or `Isa::Avx2Fma` and the stride `s` is even and at least 2: pairs `q`, `q + 1` in one vector, `src[q] + src[q + s]` and `src[q] - src[q + s]`, each times the scale with `SCALE`. This is the scalar stage's arithmetic, so the bits are unchanged (`the_avx2_radix2_last_stage_keeps_the_scalar_bits` in `tests/dft.rs`). An odd stride (mixed-radix lengths) keeps the scalar loop.
*   **Why:** the default plans at 2^11 to 2^17 of odd `log2(N)` are `Dif4` and end with this stage, which had no AVX2 form: the compiled scalar loop handled one value per step with three bounds checks and took 12.6% of the real forward transform at 2^12 (B88). With the vectors the complex transform takes 0.90x to 0.94x of its time at 2^11, 2^13, 2^15 and 2^17, and the real forward one 0.93x to 0.98x at 2^12 to 2^18 of even `log2(N)` (B88).
*   **Unsafe:** the in-place form passes one pointer as source and destination; each pair loads both inputs before it stores to the same two indices, as `radix4_last_raw` (D136).
*   **Limit:** SSE2 and NEON keep the scalar stage. Measured on one machine (Ryzen 9 3900X).


D141: the half swap of the real forward split in inline assembly
----------------------------------------------------------------
*   **Decision:** `avx2::swap_halves`, used only by `real_split_fwd_pairs`, is one `vperm2f128` instruction written with `std::arch::asm!` (options `pure, nomem, nostack, preserves_flags`), instead of `_mm256_permute2f128_pd::<0x01>(z, z)`. The result is the same permutation, so the bits do not change (`every_isa_gives_the_scalar_bits_and_the_direct_sum` and the direct-sum tests in `tests/real.rs` run it; with the immediate changed to 0 three of them fail).
*   **Why:** LLVM turns the intrinsic with one source into `vpermpd`, which on Zen 2 costs two micro-ops and about twice the latency of the `vperm2f128` in the C++ OTFFT's build. With the instruction forced the real forward transform takes 0.95x to 0.99x of its time from 2^6 to 2^16 on the Ryzen 9 3900X (B89). Only this intrinsic form was tried; other intrinsic forms of the same swap were not, as LLVM chooses the instruction for a shuffle from what it computes, not from the intrinsic.
*   **Unsafe:** inline assembly. The function has the AVX2 target features, which include AVX, so the instruction exists on every CPU that runs it; it reads and writes two registers only.
*   **Limit:** the first inline assembly in the crate, x86-64 only. Other half swaps that LLVM may compile to `vpermpd` (`mixed_stage` for lengths that are not powers of two) are not changed. Not measured on Intel, where both instructions are one micro-op.


D142: a packed split for the short real forward transforms, and no pieces for the one-thread inverse
----------------------------------------------------------------------------------------------------
*   **Decision:** (1) `RealFft::process_fwd` with `n` from 4 to 32 (`SPLIT_SCALAR_MAX`) and a half plan of any instruction set but `Isa::Scalar` on x86-64 runs `sse2::real_split_fwd_all`: every bin `0 ..= m / 2` with one `Complex` per SSE2 register, bin 0 before the loop, the scale as a constant (`SCALED`), the products and sums of the scalar `split_fwd_bins` in the same order, so the bits are the same. (2) `process_inv` on one thread (`half.threads() == 1`) runs the split on the whole halves and copies the result with one `copy_from_slice`, without `split_pieces` and the chunks; on more threads the pieces are as before (D106).
*   **Why:** at 2^4 the forward transform took 1.40x and the inverse 1.38x of the C++ OTFFT's time (B91). The scalar split was compiled to one `f64` per instruction with two branches per bin; the inverse spent about a sixth of its time in three integer divisions that only size the pieces of several threads. With both: the forward 0.83x to 0.85x of its time at 2^3 and 2^4, the inverse 0.63x to 0.75x at 2^3 to 2^5 and 0.95x to 0.96x at 2^6 to 2^8 (B91).
*   **Unsafe:** `real_split_fwd_all` reads and writes through `yp` the indices `k`, `m - k`, `m + k`, `n - k` for `k <= m / 2`, all below `n` (asserted: `n` even and at least 4, `u` of `m / 2 + 1`); the caller gives `y` alone.
*   **Limit:** the AVX2 pairs stay from 64, as in the C++ library: below they were slower (B91). The forward transform at 2^5 and 2^6 depends by up to about 25% on code placement, which this change does not fix (B91). `Isa::Scalar` keeps the scalar split; AArch64 is unchanged. Measured on one machine (Ryzen 9 3900X).


D143: the middle radix-4 stage in the C++ store order
-----------------------------------------------------
*   **Decision:** `avx2::radix4_stage` with a stride `s` that is a multiple of 4 (every middle stage of a power-of-two `Dif4` plan) handles the butterflies `q` to `q + 3` per step, two vectors per input stream, and stores each output stream's two vectors one after the other, as the C++ OTFFT's `fwdcore<n, s>` and as `radix8_mid` (D137). Other strides keep the two-at-a-time loop. The arithmetic per value is unchanged, so the bits are those of the scalar stage (`every_isa_matches_the_direct_sum_and_the_scalar_bits`, `the_last_stage_in_place_keeps_the_scalar_bits`; with a wrong factor in the new loop five tests of `tests/dft.rs` fail).
*   **Why:** at 2^10 our middle stages took about 355 ns each against 268 to 409 ns for the C++ ones (B92). With the C++ order the default plans take 0.95x to 0.97x of their time at 2^8 and 2^10 to 2^17 (B92).
*   **Limit:** the cause of the gain is not measured, as for D137. The first and last radix-4 stages are unchanged. Measured on one machine (Ryzen 9 3900X).


D144: the middle radix-16 stage as a plain loop below 4096 points
-----------------------------------------------------------------
*   **Decision:** with AVX2, a middle radix-16 stage (`n > 16`, `s >= 2`) of a plan of fewer than 4096 points runs `avx2::radix16_mid`: for each `p` its sixteen twiddle factors once, then the butterflies `q`, `q + 1` per step in a plain loop, the even outputs and then the odd ones as in `radix16_last`, without the tiles and the arrays of vectors of `radix16_stage` (D120). Same arithmetic, so the same bits (`every_isa_matches_the_direct_sum_and_the_scalar_bits`; with a wrong even output three tests of `tests/dft.rs` fail). From 4096 points the tiled stage stays.
*   **Why:** the C++ OTFFT's middle stage is such a loop, and ours took about 1.9 times its time at 2^11 (B93). With it `Dif16` takes 0.85x of its time at 2^9 and 2^10 and 0.94x at 2^11 (B93). From 4096 points the 16 input streams are 4 KB apart or more and fall into the same sets of the L1 cache; there the plain loop took 2.4 times the tiled one's time, so the bound.
*   **Limit:** no default plan runs the stage yet (B93), only plans that choose `Dif16` (`with_kernel`, tuning tables). The radix-16 first stage and the last stage with streams 4 KB apart (2^12) are unchanged. Measured on one machine (Ryzen 9 3900X).


D145: ComplexFft::new takes Dif8 at 2^15, the plans inside other plans keep Dif4
--------------------------------------------------------------------------------
*   **Decision:** with AVX2 (`Avx2`, `Avx2Fma`), `ComplexFft::new(1 << 15)` plans with `Dif8`. `Kernel::default_for_isa` is unchanged (`Dif4` at 2^15), and the plans that other plans hold keep it through `ComplexFft::new_inner`: the half plan of `RealFft::new`, Bluestein's inner plan and the parts of `TwoPhaseMixed`; the tiles of `TwoPhase` use `default_for_isa` as before (D111), and so does `with_tuning` for a length without an entry (`new_takes_dif8_at_2_15_with_avx2` in `tests/dft.rs`).
*   **Why:** with a work space off the data's 4 KB grid (a `scratch_len()` buffer, D124) `Dif8` at 2^15 (five stages) is faster than `Dif4` (eight), as the C++ OTFFT, which runs `Dif8` there: `new` takes 0.92x of its time, 1.09x of the C++ time (B94, was 1.19x). The real FFT's half plan has its work space on the grid (the upper half of the output, D125), where `Dif8` was 1.15x slower at 2^16 (B94); the other inner plans were not measured with `Dif8`, so they keep the class they had.
*   **Rejected:** `Dif8` at 2^15 in `default_for_isa` (the first version): the real transform of 2^16 took 1.15x to 1.16x of its time.
*   **Limit:** measured on one machine (Ryzen 9 3900X); the complex inverse is not measured.


D146: the twiddle setup of the middle radix-8 stage without bounds checks and branch
------------------------------------------------------------------------------------
*   **Decision:** `avx2::radix8_mid` reads the eight twiddle factors of each `p` through a raw pointer (no bounds checks; the indices are below the asserted length of the table) and conjugates them for the inverse by a sign vector made once per call, not by a branch per factor. Same values, so the same bits (with the sign of the forward and the inverse swapped three tests of `tests/dft.rs` fail).
*   **Why:** at stride 8 (2^8, 2^9) the inner loop of the stage runs only twice per `p`, so the setup of the factors was about half of the stage's instructions (B95). With the change `Dif8` at 2^9, a default plan, takes 0.97x of its time (B95).
*   **Limit:** at 2^8 no gain: the setup still broadcasts every factor into two vectors and keeps them on the stack. A table of the factors per stage, as the C++ OTFFT's, is the next step and is not done. Measured on one machine (Ryzen 9 3900X).


D147: no table of the factors of the stride-8 radix-8 stage
-----------------------------------------------------------
*   **Decision:** the middle radix-8 stage keeps reading its factors from the plan's table (D146); no table per stage is built, as D146 had named as the next step.
*   **Why:** a prototype with a table of ready vectors for the stride-8 stage (B96) removed about 240 of 5,400 instructions per call at 2^8 and no cycles, and took 1.11x of the time at 2^7. Both libraries run about 3.3 to 3.5 instructions per cycle there, so the setup is not the limit; the remaining gap at 2^7 to 2^9 is the floating-point work, which the C++ library does with fused multiply-add and another factoring of the radix-8 butterfly. Either would change the bits against the scalar stages, which the default instruction sets keep (D24).
*   **Limit:** measured on one machine (Ryzen 9 3900X), without port counters.


D148: the kept threads spin before they sleep, the barrier spins, and several threads put the strips on a 64-byte line
----------------------------------------------------------------------------------------------------------------------
*   **Decision:** three changes to the two-phase transform on several threads.
    1.  **Waiting:** a thread of the pool (`src/pool.rs`) spins for up to `SPIN` (50 us) on an atomic copy of the call counter before it sleeps on the condition variable. The caller spins on an atomic count of the threads still running before it sleeps on `done`, and wakes the threads only when one of them is asleep. The barrier between the phases is a one-shot counter (`SpinBarrier` in `src/threads.rs`) that spins for `SPIN`, then yields until the last thread arrives; it no longer sleeps.
    2.  **Strip placement:** below 2^21 (`STREAM_MIN`), a plan on several threads with at most `LINE_MAX_SHARE` (2^18) values per thread starts its strips where the rows of the input and of `x` fall on a 64-byte line (`grid(.., true)`), instead of at column 0. One thread, more values per thread (2^20 on 2 and 3 threads) and 2^21 and above are unchanged (D112).
    3.  **Work space and copies:** for a two-phase plan on several threads, `ComplexFft::work` puts the work space at the same place in a 64-byte line as `x`, as well as off its 4 KB grid (`work_offset_line`, D124). The copies of 4 values in the gather and scatter are made as arrays (`copy_piece`).
*   **Why:** the C++ OTFFT runs the same algorithm with the same shapes, and ours took 1.15x to 1.72x of its time on several threads at 2^16 to 2^18 (B97).
    *   **Waiting:** our threads slept and woke twice per call, about 15 context switches per call on 8 threads against none for the OpenMP threads of the C++ library, which spin.
    *   **Placement:** the C++ buffers are 64-byte aligned, and a `Vec` of that size starts 16 bytes past a line, so every piece of 4 values in a strided row took two lines instead of one.
    *   **Result:** 0.55x to 0.90x of the time on several threads from 2^16 to 2^18, and 0.88x to 0.97x at 2^21 and 2^22 (B97).
*   **Rejected:**
    *   Rows on a line at every share: 2^20 on 2 and 3 threads took 1.1x to 1.3x of the time.
    *   `Dif8` or `Dif16` tiles: not faster (B97).
    *   The array copies alone gave 0.93x at 2^18 on 2 threads, since the cycles were cache misses.
*   **Cost:** after each call, every kept thread spins for up to 50 us before it sleeps, so a plan called rarely spends that much CPU time per thread and call.
*   **Limit:** measured on one machine (Ryzen 9 3900X). `SPIN` and `LINE_MAX_SHARE` were not swept, and the share rule rests on 2^19 and 2^20 on 2 to 4 threads. A buffer that is only 8-byte aligned is not placed.

D149: two-phase from 4 threads at 2^16 and from 5 at 2^17; the real FFT of 2^18 keeps 6
---------------------------------------------------------------------------------------
*   **Decision:** `ComplexFft::min_threads` is 4 at 2^16 and 5 at 2^17 (both were 6, D117); 2^18 (3), 2^19 and above (2) and `THREADS_MIN_LEN` (2^16) are unchanged. `RealFft::min_threads` keeps 6 at 2^18 instead of following its half plan's new 5; from 2^19 it follows the half plan as before (D118).
*   **Why:** D148 made the two-phase plan faster on several threads, and B98 measured where it now beats the plain plan: 2^16 on 4 threads 0.94x and on 5 threads 0.69x (every round), 2^17 on 5 threads 0.95x (4 of 5 rounds). The real FFT of 2^18 on 5 threads lost with a two-phase half plan (inverse 1.11x, forward 0.98x), and 2^15 paid only on 12 threads.
*   **Limit:** measured on one machine (Ryzen 9 3900X), forward only for the complex transform.

D150: tight strided copies in the two-phase transform; 2^19 on threads in strips of 4 again
-------------------------------------------------------------------------------------------
*   **Decision:** the two-phase transform (`src/threads.rs`) copies the strided pieces of a strip with `copy_rows`, a loop of a fixed width (4, 8 or 16 values) with `ptr::copy_nonoverlapping`, in the gather of phase 1 and the stores of both phases, where the rows start on a 64-byte line and the strip does not wrap. Pieces of 8 and 16 values are copied that way only with at most one thread per core of the CPUs the process may use (`affinity::cores`; one core where it is unknown). 2^19 on two or more threads runs the C++ library's shape `M = 2^10`, strips of 4, again; D115 is superseded. The other cases keep the copies of slices.
*   **Why:** B99 left 2^19 on 4 threads at about 1.3x of the C++ time with each phase alone as fast as the C++ one. B100 bisected it: the copies alone took 1.3x of the C++ pass's time, a plain Rust loop of the same copies matched the C++ pass, and ours ran about twice its instructions (17 M against 8.2 M a call), about 20 more for each 64-byte piece (slices, bounds checks, a branch for the wrapping strip, values on the stack). That much work around each copy leaves fewer loads and stores in flight, so the strided lines come from memory more slowly. The tight loop removes it: 2^19 on 2 to 24 threads takes 0.84x to 0.94x of the earlier time, 2^18 from 3 threads 0.86x to 0.94x, 2^22 from 2 threads 0.88x to 0.96x (B100); against the C++ library 2^19 on 4 and 6 threads goes from 1.21x and 1.29x to 1.11x and 1.08x.
*   **Rejected:** tight copies everywhere: where the rows start 16 bytes past a line they lost (2^19 on one thread 1.36x, 2^20 on 1 to 3 threads 1.10x to 1.35x), and pieces of 8 on 16 to 24 threads of 12 cores lost 1.05x to 1.10x at 2^20 (B100). Why the wider pieces lose with more threads than cores was not looked into.
*   **Safety:** `copy_rows` is `unsafe`; its callers state that every piece lies inside its buffer and the two do not overlap, as the copies of slices checked. `the_tight_copies_of_8_values_keep_the_bits_of_the_slice_copies` (`src/threads.rs`) runs it at 2^20 on 4 threads against the slice copies, both directions, bit for bit; the threaded tests of `tests/threads.rs` and `tests/real_threads.rs` run the strips of 4 against the direct sum.
*   **Limit:** measured on one machine (Ryzen 9 3900X), forward only. The core rule rests on 2^20 on 12 to 24 threads.


D151: tight streamed stores in the two-phase transform
------------------------------------------------------
*   **Decision:** from `STREAM_MIN` (2^21) the stores of whole strips in both phases of the two-phase transform go through `copy_rows_to`: a loop of `_mm_stream_pd` of fixed width (4, 8 or 16 values), under the same conditions as D150's tight copies and where the destination is 16-byte aligned. `stream_row` stays for the strip that wraps and the other cases. x86-64 only, as the streamed stores (D112).
*   **Why:** `stream_row` is a call that is not inlined, with its own head and slices, for each 64-byte piece: the cost per piece that D150 found to slow the copies. Without it 2^22 on 2 and 3 threads takes 0.92x of the earlier time, 0.99x and 1.01x of the C++ OTFFT's (1.07x and 1.09x before), and every cell at 2^21 and 2^22 on 1 to 24 threads is 0.87x to 1.04x of the C++ time (B101).
*   **Safety:** `copy_rows_to` is `unsafe`, with `copy_rows`'s contract; it checks the 16-byte alignment `_mm_stream_pd` needs itself, and every step is a whole number of 16-byte values. `the_tight_streamed_copies_keep_the_bits_of_the_streamed_rows` (`src/threads.rs`) runs it at 2^21 against `stream_row`, both directions, bit for bit; it fails with a broken copy.
*   **Limit:** measured on one machine (Ryzen 9 3900X), complex forward only.


D152: the Windows power mode is reported only under the Balanced plan
---------------------------------------------------------------------
*   **Context:** D131 adds `power mode NAME` from `PowerGetEffectiveOverlayScheme` to the plan text. On a machine with the *Ultimate Performance* plan the line read `power mode Balanced` although the user had set *Best performance* (the registry value `ActiveOverlayAcPowerScheme` did change): the overlay belongs to the *Balanced* plan only, and under another plan Windows ignores it and answers *Balanced* (seen on 2026-12-21 on a Core Ultra 7 268V; four Standard runs showed no difference in noise or speed between the two modes there, nothing is claimed about it).
*   **Decision:** `power::read` adds the power mode only when the active plan is the built-in *Balanced* plan (its fixed identifier) or Windows does not say which plan is active (`power_mode_applies`). Under any other plan the line has the plan name only.
*   **Limit:** the rule is from one machine's behaviour and from Settings hiding the slider under other plans; a Windows version where an overlay works under another plan would lose its mode line. The profile keeps whatever the plan text says, so older files still have a mode where the old rule wrote one.


D153: `Isa::Avx512`, the AVX2 stages compiled with AVX-512, chosen only by asking for it
----------------------------------------------------------------------------------------
*   **Decision:** `Isa` gets a variant `Avx512` (PLN-8). It needs AVX2 and the AVX-512 subsets F, DQ and VL, the subsets of the C++ library's AVX-512 backend (C++ D32), checked in `Isa::is_available`. Its stages are those of `avx2.rs` compiled a third time, as the module `avx2::evex` with the target features `avx2,avx512f,avx512dq,avx512vl`, so the compiler may use the EVEX encoding, the registers 16 to 31 and its own 512-bit code; the complex multiplication is that of `plain`, without fused multiply-add, so `Avx512` gives the bits of `Scalar` (and of `Avx2`). Everywhere the code took `Avx2` or `Avx2Fma` for "has the AVX2 stages" it takes `Avx512` too (`Isa::has_avx2_stages`), and where it took only `Avx2` for "has them with the scalar bits" (the mixed radices, the mixed two-phase transform, `other_length`) it takes `Avx512` too (`Isa::has_plain_avx2`). The tuning file names it `avx512`. `Isa::detect()` does not return it: a caller asks for it with `with_isa`, `with_kernel_isa` or `RealFft::with_kernel_isa`.
*   **Why:** it is the step of the C++ library's own port (C++ D32) and the base the 512-bit kernels go into (D154): every stage that has no 512-bit form runs in `evex`. On a Ryzen 9 9950X it alone took 0.84x to 0.99x of the AVX2 time for `Dif8`, `Dif16` and `Dit16` from 2^7 and 0.92x to 1.02x for `Dit8` (the radix-8 and radix-16 butterflies need more than 16 registers), and 0.98x to 1.04x for `Dif4` and `Dit4` (B102). The bits stay those of the scalar stages, so D24 and D128 have no objection to the set; `detect()` stays as it is because the goal is judged against the C++ AVX2 backend (D127), and a default that picks a different instruction set on some machines changes what that comparison measures. That is for the owner of the goal to decide.
*   **Rejected:** a separate `Avx512Fma` (another set to test, and FMA gave 0% to 10% with AVX2, D128; left until a measurement asks for it); the AVX-512 subsets in the features of `plain` (a plan with `Avx2` would no longer run on a CPU without them).
*   **Safety:** the stages of `evex` are those of `plain`, with their safety comments; a plan has `Avx512` only if `is_available` found every feature of the module. `every_isa_matches_the_direct_sum_and_the_scalar_bits` and the other `Isa::ALL` tests run them on this CPU; `avx512_has_the_avx2_bits_and_the_direct_sum_at_long_lengths` runs them from 2^12 to 2^20 plain and on 1 and 3 threads. In the binary, the registers 16 to 31 and ZMM appear only in functions of `avx2::evex` (and `avx512`), so the other sets run on a CPU without AVX-512 (checked with `objdump` of `ffttune`, 2026-12-21).
*   **Limit:** one CPU with AVX-512 (Ryzen 9 9950X, Zen 5, which runs 512-bit code at full clock). On CPUs that lower their clock for 512-bit work (Skylake-SP, Cascade Lake) not measured.
*   **Superseded in part** by D155: `detect()` chooses `Avx512`.


D154: 512-bit middle stages of `Dif8`, and `Dif8` as the default class of `Avx512`
----------------------------------------------------------------------------------
*   **Decision:** `src/avx512.rs` holds the stages with one `__m512d` of four complex values. The first is `radix8_mid`, the middle stages of `Dif8` (stride 4 and more): for each `p` its eight twiddle factors once, then the butterflies `q` to `q + 3` in one vector per input stream, the loop of `avx2::plain::radix8_mid` (D137) on twice the width. A plan with `Avx512` runs it where the AVX2 form would run, and `avx2::evex` elsewhere (`avx512_stage!`). AVX-512 has no `addsub`: the multiplication adds the second product with the sign of its real lanes flipped, which is IEEE 754's subtraction, so the bits stay those of the scalar stages. `Kernel::default_for_isa(n, Avx512)` is `Dif8` from 2^6 (the rule of AVX2 below).
*   **Why:** with it `Dif8` on `Avx512` takes 0.77x to 0.88x of the time of `Dif8` on `Avx2` from 2^7 to 2^18 and 0.92x to 0.98x from 2^19 (B102), and it is the fastest class on `Avx512` at every length from 2^6 to 2^22, 7% or more ahead of the next. A plan from `with_isa(n, Avx512).with_threads(1)` took 0.69x to 0.88x of the time of `ComplexFft::new` from 2^8 to 2^18 and 0.92x to 0.97x from 2^19 (B102). The C++ library's AVX-512 backend has 512-bit forms of `DIF8`, `DIT8`, `DIF16` and `DIT16` (C++ D95).
*   **Rejected for now:** 512-bit forms of the other classes. On `Avx512` they took at least 1.07x of `Dif8`'s time (`Dit8` at 2^22), most 1.15x to 3.5x; a 512-bit form would have to gain more than that to change the default. They are the next kernels if a tuning run or another CPU says otherwise.
*   **Safety:** each function of `avx512.rs` is `unsafe` for its target features only; the bounds are asserted on entry and every load and store states why it stays inside them. `radix8_mid_has_the_bits_of_the_avx2_stage` (`src/avx512.rs`) runs it for every stride from 4, plans of 2^5 to 2^12, both directions, with and without a scale, against the AVX2 form bit for bit; the tests of D153 run it inside whole plans against the direct sum.
*   **Limit:** one CPU (Ryzen 9 9950X), forward, one thread. The real FFT with `Avx512` gained less and lost at some lengths (1.02x to 1.09x at 2^7, 2^8, 2^18 and 2^21, B102), and the C++ library was not built on this machine, so `Avx512` has not been compared with it. Not measured: other thread counts, the inverse.


D155: `Isa::detect()` chooses `Avx512` where the CPU has it
-----------------------------------------------------------
*   **Decision:** `Isa::detect()` returns `Avx512` on a CPU with AVX2 and AVX-512 F, DQ and VL, else `Avx2`, `Sse2` or `Scalar` as before (D40). So `ComplexFft::new`, `with_kernel`, `RealFft::new`, `RealDct`, the mixed-radix and Bluestein plans and the two-phase transforms use it there. Two rules follow. (1) `with_tuning` on `Avx512` takes, for a length without an `avx512` entry, the class of the table's `avx2` entry on `Avx512` (the same classes; tables written by `ffttune` on AVX2 keep working; C++ D93 does the same), then the `avx2fma` opt-in of D130. (2) The default class of `Avx512` at 2^7 is `Dif16`, as with AVX2, so that `new(128)` keeps its one-function transform (D138): 0.94x of the time of `Dif8` there (B103). On x86-64 the goal of D116 is judged against the C++ backend of the instruction set that otfft-rs's default runs: the AVX-512 backend on a CPU with AVX-512 (`--cpp-backend avx512`, the C++ `AUTO` from v11.6.0-rc4, C++ D93), the AVX2 backend elsewhere. Decided by the project owner on 2026-12-21.
*   **Why:** `Avx512` gives the bits of `Scalar`, so D24's reason to keep `detect()` on a set does not apply; and on a Ryzen 9 9950X `new` took 0.71x to 0.97x of the time of the AVX2 build at most lengths on one thread (complex 0.71x to 0.88x from 2^8 to 2^18), the real FFT 0.71x to 0.99x, and 0.74x to 1.00x on 4 and 16 threads from 2^16; three cells were 1.01x to 1.03x (complex 2^6, real 2^5, real 2^22 on 16 threads), which were 1.00x, 0.98x and 0.98x in the run before (B103). D127 compared with C++ AVX2 so that both sides run the same instruction set; with `detect()` choosing `Avx512` that same reason makes the C++ AVX-512 backend the measure on such a CPU.
*   **Rejected:** keeping `detect()` on `Avx2` and AVX-512 an opt-in (D153; the owner chose otherwise); `Dif8` at 2^7 (B103, above); ignoring `avx2` tuning entries on `Avx512` (every table written so far would stop working on an AVX-512 CPU).
*   **Limit:** one CPU with AVX-512, which runs 512-bit code at full clock; on CPUs that lower their clock for it (Skylake-SP, Cascade Lake) the default may be slower than AVX2, not measured; a caller can ask for `Avx2` with `with_isa` or `with_kernel_isa`. Not measured: the inverse, the DCT, mixed and Bluestein lengths (they gain only the stages of D153), and the C++ AVX-512 backend on this machine, so where the goal stands on AVX-512 CPUs is not known. On this machine the default plans now differ from those measured on the Ryzen 9 3900X; the built-in class table rests on this one measurement for `Avx512`.


D156: the system score is a geometric mean of MFLOPS over the powers of two
---------------------------------------------------------------------------
*   **Decision:** `bench-core/src/kpi.rs` computes, from the rows of a profile, the geometric mean of `5 N log2 N / time` (complex) and `2.5 N log2 N / time` (real) in MFLOPS over the otfft-rs `new` rows on one thread and `Isa::detect()` at the powers of two 2^4 to 2^22, per kind, and the geometric mean of the two kinds (UI-27). Wrong rows are left out, noisy rows stay in and are counted; a kind with fewer than three lengths has no score; a score that does not cover both kinds and all 19 lengths is called partial. The number is computed whenever it is shown (window, command line, opened profile), not stored in the file.
*   **Why:** the user asked for a KPI of the current system after a benchmark; options chosen: otfft-rs speed on this system, from the powers of two. MFLOPS with the FFT convention does not grow with the length, so the long lengths do not dominate; the geometric mean weighs a relative gain the same at every length and every kind. Noisy rows stay in because the first version, which dropped them, left a different two or three lengths out of every run, so no two scores covered the same lengths. Not stored, so the file format (D75) is unchanged and an older profile gets a score too.
*   **Limit:** it is the speed of otfft-rs, not of the CPU in general: a change in the library changes it, and it says nothing about the other libraries or the thread rows. It varies with the noise of the run (B104: 15% between the lowest and the highest of four runs on one machine), so two machines compare only under comparable conditions. The 5 N log2 N count is a convention (the real transform's 2.5 is half of it), not the number of operations the code does. The scale is not normalised to a reference machine.


D157: a run ends with a popup of the score, and Loop repeats the run
---------------------------------------------------------------------------

*   **Decision:** after a run that has a system score (D156) the window opens a popup with the score. A *Loop* button next to *Start* repeats the same run, back to back, until *Stop*; the popup then lists the score of each finished run with the least, mean and greatest (UI-28). No popup between the runs of a loop; a cancelled run, a repeat of noisy rows or a run with no score gives none (a run with no score ends the loop, as it would never get one).
*   **Why:** the user asked for a Loop button and a popup with the score at the end of a Run. The spread of a loop shows the noise of the system (B104 measured 15% between four runs), which one run cannot.
*   **Limit:** the loop replaces the shown results with each new run; only the scores are kept, not the profiles of the earlier runs. The mean is arithmetic, of scores that are themselves geometric means.


D158: a *Spectrum* view of the settings of an FFT channel
---------------------------------------------------------------------------

*   **Decision:** the window gets a second view, *Spectrum* (UI-29), chosen in the header next to *Benchmark*. Its left panel has the settings of an FFT channel of a measuring system (data size, window type with its side lobe in the name, frequency weighting, overlap, amplitude spectrum) and a test signal of tones, sweeps and noise; the middle shows the averaged spectrum above the spectrogram on one frequency axis. The computing is `bench-core/src/spectrum.rs`, without a window: periodic cosine-sum windows, the A and C weighting of IEC 61672-1 as a gain per bin, blocks stepped by the overlap, each transformed with `RealFft::fwd0`, scaled so that a sine on a bin reads its amplitude whatever the window (twice the bin over the sum of the window, once at 0 and N/2), averaged by power, PSD over the noise bandwidth `fs Σw² / (Σw)²`. The spectrogram is in dB with a one-hue blue ramp from the surface (the sequential ramp of the dataviz guidance), reduced to at most 1024 by 512 cells by taking the greatest value of each. The analysis runs on a thread of its own; the view cannot be chosen during a run.
*   **Why:** the user asked for a frequency diagram of the FFT settings (data size, window type, frequency weighting) as a channel's settings page has them; options chosen: a built-in tone generator, and the spectrum with the spectrogram. A generator needs no file and shows the effect of each setting at once: the default signal has a tone at −80 dB 4 kHz from a 0 dB tone, under the leakage of the rectangular window and clear of it with Hanning (`the_default_signal_shows_the_small_tone_with_hanning_and_hides_it_with_no_window`), and a sweep that the spectrogram shows and the average spreads out. Averaging by power is what an analyser does for RMS and PSD, and it keeps the average independent of the phase of each block. The greatest value per cell keeps a narrow line visible however far the grid is reduced. No analysis during a run, because a thread transforming next to the measurement would disturb it (UI-5).
*   **Rejected:** a WAV file as the signal (an option offered, not chosen); a spectrogram in a rainbow colour map (the dataviz guidance: one hue for magnitude); averaging the amplitudes (biased low for noise).
*   **Limit:** *Bin reduction* and *Group name* of the channel settings are not built (it is not known here what the reduction of the C++ measuring system does). The frequency axis is linear only, so the A and C weightings, which are defined on a log axis, are hard to read below 1 kHz (superseded by D159, which adds a log axis). A signal of 10 s at 192 kHz with 90 % overlap keeps about 10 million values of the spectrogram (about 77 MB) while it is shown. The dark theme of the spectrogram is checked by a test of the ramp, not looked at.


D159: a log frequency axis for the *Spectrum* view, and one frequency axis for both diagrams
---------------------------------------------------------------------------

*   **Decision:** the *Spectrum* view (UI-29, D158) gets a *Frequency axis* setting, *Linear* or *Log*, for both diagrams. On the log axis the plots' x is log10 of hertz, 0 Hz is left out and the grid has lines at 1, 2 and 5 of each decade, the decades stronger, labelled in hertz. The spectrogram is resampled to 1024 columns of equal log width between the lower edge of bin 1 and the upper edge of the last bin (`spectrum::log_edges`, `log_columns`); each column is the greatest of the bins whose centre it holds, or the bin under its middle where a column is narrower than a bin (`reduce_columns`). On either axis both diagrams start from the edges of the spectrogram (`default_x_bounds`) and have y axes of one width (80 points), and each axis has its own plots and link group.
*   **Why:** the user asked for a log frequency axis. It is where the A and C weightings (defined on a log axis) and the tones below 1 kHz can be read. Resampling the columns, rather than stretching linear ones, keeps every low bin as wide as it is on the axis and keeps the 1024 columns of the image where the axis has room for them; the greatest value keeps a narrow line visible, as in D158. The common start and y-axis width fix a misalignment seen on the log axis (10 Hz about 60 points apart between the two diagrams) and, slightly, on the linear one: each plot fitted its own data, and the link of the axes acts only once one is dragged or zoomed. Separate plots and link groups per axis keep the bounds of one axis from being taken for the other's.
*   **Rejected:** egui_plot's own `log_grid_spacer` (it spaces the marks of a linear axis, not a log one); stretching the linear image on a log axis (the low bins would be a few pixels wide).
*   **Limit:** on the log axis the lowest bins are a few hertz wide, so the first decade shows few, wide columns at small data sizes. A y-axis label wider than the common width (a long linear value) moves one diagram's frequencies against the other's. Looked at in the light theme on Linux only.
