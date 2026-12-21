Benchmarks
==========

Rule: a speed claim in a doc or commit message needs a line here (AGENTS.md rule 9). Compare with
the C++ library only on the same machine.

B1: complex forward, otfft-rs against RustFFT (step 0 baseline)
----------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, AVX2), Linux 7.0.0-44-generic.
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), `bench` profile (release), no
    `target-cpu` flag.
*   **Crates:** rustfft 6.4.1, criterion 0.8.2.
*   **Command:** `cargo bench --bench complex_fft -- --warm-up-time 1 --measurement-time 2`
*   **What:** `f64` complex, in place, forward, no scaling, caller-owned scratch, power-of-two
    lengths. Median of criterion's estimate. Short runs (2 s): treat differences under ~10% as
    noise.

| N         | otfft-rs  | rustfft   | otfft-rs / rustfft |
|----------:|----------:|----------:|-------------------:|
| 16        | 189 ns    | 14.6 ns   | 12.9x slower       |
| 64        | 858 ns    | 63.1 ns   | 13.6x              |
| 256       | 3.80 µs   | 300 ns    | 12.7x              |
| 1024      | 17.3 µs   | 2.20 µs   | 7.9x               |
| 4096      | 99.6 µs   | 13.8 µs   | 7.2x               |
| 16384     | 392 µs    | 71.7 µs   | 5.5x               |
| 65536     | 1.72 ms   | 338 µs    | 5.1x               |
| 262144    | 6.34 ms   | 1.38 ms   | 4.6x               |
| 1048576   | 60.9 ms   | 15.2 ms   | 4.0x               |

**Reading:** the scalar radix-2 baseline is 4x to 14x slower than RustFFT. The gap is largest for
small N, where radix-2 does the most passes and RustFFT uses unrolled butterflies. No C++ numbers
yet: they need the C++ library built and run on this machine.

B2: radix-4 stages (step 3, first kernel)
-----------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1).
*   **Command:** `cargo bench --bench complex_fft -- --warm-up-time 2 --measurement-time 6 --noplot`
*   **What:** as B1, with radix-4 Stockham stages and one radix-2 stage when log2(N) is odd (D8).
    The runs of B1 and B2 are different sessions on a shared machine: RustFFT's own time moved by
    up to 25% between two B2 trial runs. The ratio to RustFFT in the same run is the number to
    read; N = 64 and 256 were disturbed in this run (both libraries 17% to 29% slower than in the
    previous trial), so treat those two rows as +-15%.

| N         | otfft-rs  | rustfft   | otfft-rs / rustfft | B1 ratio |
|----------:|----------:|----------:|-------------------:|---------:|
| 16        | 168 ns    | 15.0 ns   | 11.2x slower       | 12.9x    |
| 64        | 876 ns    | 73.9 ns   | 11.9x              | 13.6x    |
| 256       | 3.82 µs   | 311 ns    | 12.3x              | 12.7x    |
| 1024      | 14.8 µs   | 1.84 µs   | 8.1x               | 7.9x     |
| 4096      | 63.9 µs   | 9.74 µs   | 6.6x               | 7.2x     |
| 16384     | 289 µs    | 49.3 µs   | 5.9x               | 5.5x     |
| 65536     | 1.21 ms   | 248 µs    | 4.9x               | 5.1x     |
| 262144    | 5.42 ms   | 1.21 ms   | 4.5x               | 4.6x     |
| 1048576   | 29.6 ms   | 9.94 ms   | 3.0x               | 4.0x     |

**Reading:** the absolute time of otfft-rs falls by about 15% to 50% (1024: 17.3 to 14.8 µs;
2^20: 60.9 to 29.6 ms), but the ratio to RustFFT hardly moves up to N = 65536, which is inside
the noise. Only N = 2^20 clearly gains on RustFFT (4.0x to 3.0x). Radix 4 alone does not close
the gap; RustFFT's lead at small N comes from unrolled butterflies, which radix 8 and 16 and SIMD
(steps 3 and 4) address.

B3: radix-8 stages (step 3, second kernel)
------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1).
*   **Command:** `cargo bench --bench complex_fft -- --warm-up-time 2 --measurement-time 5 --noplot
    --save-baseline <name>`, once per variant, one after the other in the same session on an idle
    machine (load average under 2, RustFFT within 5% between the passes, except N = 16 at 17%).
*   **Variants:** `radix4` is the code of B2 (`main` at 19f5fbc). `radix8 v1` is a direct
    radix-8 stage (one butterfly per step, arrays of 8 values). `radix8 tiled` is the stage of D9
    (tiles of 8 elements, a pair of input streams at a time).

| N         | radix4    | radix8 v1 | radix8 tiled | tiled / radix4 | tiled / rustfft | radix4 / rustfft |
|----------:|----------:|----------:|-------------:|---------------:|----------------:|-----------------:|
| 16        | 165 ns    | 166 ns    | 84.0 ns      | 0.51           | 5.4x            | 12.4x            |
| 64        | 729 ns    | 779 ns    | 337 ns       | 0.46           | 5.3x            | 11.7x            |
| 256       | 3.24 µs   | 3.26 µs   | 1.56 µs      | 0.48           | 5.5x            | 10.7x            |
| 1024      | 14.6 µs   | 14.7 µs   | 7.83 µs      | 0.54           | 4.3x            | 8.1x             |
| 4096      | 62.4 µs   | 70.4 µs   | 39.2 µs      | 0.63           | 4.0x            | 6.3x             |
| 16384     | 288 µs    | 313 µs    | 187 µs       | 0.65           | 3.8x            | 5.7x             |
| 65536     | 1.23 ms   | 1.44 ms   | 847 µs       | 0.69           | 3.4x            | 5.1x             |
| 262144    | 5.41 ms   | 6.55 ms   | 3.95 ms      | 0.73           | 3.3x            | 4.5x             |
| 1048576   | 29.4 ms   | 31.9 ms   | 22.7 ms      | 0.77           | 2.3x            | 2.9x             |

The ratios to RustFFT use the RustFFT time of the same pass.

**Reading:** the direct radix-8 stage (v1) was no faster than radix 4 and 9% to 21% slower from
N = 4096. The tiled stage takes 23% to 54% less time than radix 4 at every length, and is 2.3x to
5.5x slower than RustFFT. The gain also appears at N = 16, where cache sets cannot matter, so the
tiling does more than avoid cache-set conflicts; the cause of the slow v1 was not isolated
(candidates: the streams `N/8` apart share cache sets, the arrays and closures of v1, and bounds
checks). The same tiling may help the radix-4 stage; not tried.

B4: the last radix-4 stage without twiddles, and tiling it
-----------------------------------------------------------
*   **Machine, compiler, crates, command:** as B3 (`--save-baseline <name>`, one pass per variant
    in the same session, load average under 2). N = 2^11 and 2^17 were added to the benchmark.
*   **Variants:** `main` is the code of B3. `A` replaces the general radix-4 stage by a last-stage
    function without twiddle multiplications (the stage only runs with `n = 4`, where `p = 0` and
    all three twiddles are 1). `B` is A with tiles of 8, reading the four input streams before
    writing the four output streams (as the radix-8 stage of D9).
*   **Last stage** is the stage that ends the run: `r4` for log2(N) mod 3 = 2, `r2` for 1, none
    for 0. Only the `r4` rows are changed by A and B; the other rows show the noise.

| N         | last | main      | A         | B         | A / main | B / main | B / A |
|----------:|:----:|----------:|----------:|----------:|---------:|---------:|------:|
| 16        | r2   | 87.6 ns   | 68.9 ns   | 68.2 ns   | 0.79     | 0.78     | 0.99  |
| 64        | none | 346 ns    | 338 ns    | 330 ns    | 0.98     | 0.96     | 0.98  |
| 256       | r4   | 1.60 µs   | 1.51 µs   | 1.55 µs   | 0.95     | 0.97     | 1.02  |
| 1024      | r2   | 7.88 µs   | 7.79 µs   | 7.76 µs   | 0.99     | 0.99     | 1.00  |
| 2048      | r4   | 17.0 µs   | 15.9 µs   | 16.4 µs   | 0.93     | 0.96     | 1.03  |
| 4096      | none | 39.5 µs   | 39.0 µs   | 38.6 µs   | 0.99     | 0.98     | 0.99  |
| 16384     | r4   | 195 µs    | 181 µs    | 179 µs    | 0.93     | 0.92     | 0.99  |
| 65536     | r2   | 868 µs    | 852 µs    | 848 µs    | 0.98     | 0.98     | 1.00  |
| 131072    | r4   | 1.83 ms   | 1.76 ms   | 1.78 ms   | 0.96     | 0.98     | 1.01  |
| 262144    | none | 4.06 ms   | 4.01 ms   | 3.93 ms   | 0.99     | 0.97     | 0.98  |
| 1048576   | r4   | 22.8 ms   | 22.9 ms   | 23.6 ms   | 1.01     | 1.04     | 1.03  |

**Reading:** the rows that A and B do not change (r2, none) move by 1% to 4% between passes, and
N = 16 by 21%, so differences of a few percent are noise. A takes 4% to 7% less time than main at
N = 256, 2048, 16384 and 131072 (the unchanged rows move 1% to 4%), and nothing at N = 2^20. B is
no better than A (0.98 to 1.03 of A) and slower at 2^20. Tiling does not help a stage with four
streams, where it helped the radix-8 stage with eight (B3); that fits the cache-set explanation
for B3 but does not prove it, since B3 also gained at N = 16.

B5: against RustFFT and FFTW, with the method of the C++ benchmark
-------------------------------------------------------------------
*   **Machine, compiler:** as B1 (Ryzen 9 3900X, Linux 7.0.0-44-generic, rustc 1.100.0), idle
    (load average 0.3 after the run). **FFTW:** 3.3.10 from the Debian package, one thread.
    **RustFFT:** 6.4.1. **Code:** `otfft-rs` after D10 (radix-8 stages in tiles).
*   **Command:** `cargo bench --features fftw --bench vs_fftw -- --noplot --save-baseline fftw1`
    (needs `libfftw3-dev`; D11). criterion with 10 samples of 3 s per case, median shown.
*   **What is timed:** as in the C++ benchmark: one forward unnormalised complex transform with
    the plan built. `otfft-rs` works in place and the time includes copying the input into its
    work buffer; RustFFT and FFTW work out of place and do not copy. FFTW is planned with
    `FFTW_MEASURE` and `FFTW_ESTIMATE`, planning limited to 10 s. Input: random numbers in
    [-1, 1]. Every result was compared with RustFFT before it was timed (relative error below
    1e-9, no case was refused). MFLOPS are "equivalent", 5 N log2(N) divided by the time, as in
    the C++ benchmark.
*   **Differences from the C++ benchmark:** criterion statistics instead of 11 batches of 2 ms;
    data not aligned to 64 bytes (FFTW's buffers are, ours come from `Vec`); a different FFTW
    build (the C++ numbers use 3.3.10 built from the tarball with AVX2); no 12-thread run; powers
    of two only.

| N         | otfft-rs  | rustfft   | fftw-measure | fftw-estimate | otfft-rs / fftw-measure | MFLOPS otfft-rs | MFLOPS fftw-measure |
|----------:|----------:|----------:|-------------:|--------------:|-----------------------:|----------------:|--------------------:|
| 16        | 73.5 ns   | 13.9 ns   | 15.3 ns   | 15.4 ns   |  4.8x |   4354 |  20891 |
| 32        | 132.0 ns  | 27.8 ns   | 33.1 ns   | 32.8 ns   |  4.0x |   6060 |  24180 |
| 64        | 345.3 ns  | 64.0 ns   | 61.3 ns   | 61.4 ns   |  5.6x |   5561 |  31323 |
| 128       | 751.4 ns  | 138.3 ns  | 125.1 ns  | 124.7 ns  |  6.0x |   5962 |  35806 |
| 256       | 1.53 µs   | 298.0 ns  | 276.1 ns  | 274.6 ns  |  5.5x |   6690 |  37082 |
| 512       | 3.80 µs   | 751.8 ns  | 627.0 ns  | 610.0 ns  |  6.1x |   6062 |  36748 |
| 1024      | 7.92 µs   | 1.79 µs   | 1.49 µs   | 1.46 µs   |  5.3x |   6466 |  34393 |
| 2048      | 16.59 µs  | 4.06 µs   | 3.60 µs   | 3.66 µs   |  4.6x |   6789 |  31267 |
| 4096      | 40.55 µs  | 9.54 µs   | 9.96 µs   | 9.57 µs   |  4.1x |   6061 |  24678 |
| 8192      | 86.88 µs  | 21.43 µs  | 20.43 µs  | 21.10 µs  |  4.3x |   6129 |  26062 |
| 16384     | 185.01 µs | 47.89 µs  | 56.31 µs  | 58.85 µs  |  3.3x |   6199 |  20367 |
| 32768     | 430.29 µs | 105.85 µs | 124.20 µs | 122.09 µs |  3.5x |   5712 |  19787 |
| 65536     | 872.08 µs | 244.52 µs | 270.15 µs | 263.05 µs |  3.2x |   6012 |  19407 |
| 131072    | 1.80 ms   | 549.40 µs | 578.26 µs | 574.04 µs |  3.1x |   6190 |  19267 |
| 262144    | 4.22 ms   | 1.21 ms   | 1.32 ms   | 1.35 ms   |  3.2x |   5594 |  17868 |
| 524288    | 10.62 ms  | 3.45 ms   | 5.16 ms   | 5.15 ms   |  2.1x |   4690 |   9647 |
| 1048576   | 24.27 ms  | 8.76 ms   | 12.37 ms  | 12.34 ms  |  2.0x |   4321 |   8479 |
| 2097152   | 52.93 ms  | 19.88 ms  | 26.51 ms  | 26.68 ms  |  2.0x |   4160 |   8305 |
| 4194304   | 110.07 ms | 48.96 ms  | 83.80 ms  | 250.79 ms |  1.3x |   4192 |   5506 |

(Times: median of criterion's estimate; the ratio is time of `otfft-rs` over time of FFTW with
`FFTW_MEASURE`, so 3.3x means 3.3 times slower.)

**Reading:** `otfft-rs` is 1.3x to 6.1x slower than FFTW with `FFTW_MEASURE`: 4.0x to 6.1x for N
up to 2048, 3.1x to 4.3x from 4096 to 262144, and 2.0x to 2.1x from 2^19 to 2^21; at 2^22 the gap
is 1.3x, because FFTW's time rises there (84 ms against 49 ms for RustFFT). RustFFT takes up to
20% more time than FFTW for N from 512 to 2048, and equal time or up to 15% less from 4096 to
262144; from 2^19 it takes 1.3x to 1.7x less. `FFTW_ESTIMATE` is as fast as `MEASURE` everywhere
except N = 2^22 (251 ms against 84 ms). Equivalent MFLOPS of `otfft-rs` stay between 4100 and
6800 while FFTW's fall from about 37000 (N = 256) to 5500 (2^22). The flat MFLOPS up to 2^18
suggest that the scalar code is limited by instruction count and not by memory (not tested), which
is what the SIMD step (4) addresses.

The C++ `docs/benchmarks.md` reports OTFFT as fast as FFTW up to N = 64 and within 1.3x up to
N = 16384 on the same machine model. `otfft-rs` is not there yet: that is the gap that steps 3
(radix 16, the table of the fastest class) and 4 (SIMD) are to close. These numbers are from a
different session and FFTW build than the C++ ones, so they are not a head-to-head comparison.

B6: the three classes side by side (Dif4, Dif8, Dif16)
-------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average about 1 before and after.
*   **Command:** `cargo bench --bench complex_fft -- --warm-up-time 2 --measurement-time 5
    --noplot --save-baseline kern3`: one pass, every class in the same session (D12).
*   **What:** as B1 (in place, no scaling, no copy), median of criterion's estimate. One pass
    only: differences under about 5% are within the noise of this machine (B3, B4).
*   **Classes:** `Dif4` is not tiled (B2). `Dif8` and `Dif16` work on tiles of 8 butterflies
    (D9, D13).

| N         | Dif4      | Dif8      | Dif16     | fastest | Dif16 / Dif8 | Dif4 / Dif8 | rustfft   |
|----------:|----------:|----------:|----------:|:-------:|-------------:|------------:|----------:|
| 16        | 147 ns    | 78 ns     | 96 ns     | Dif8  | 1.23 | 1.89 | 14 ns     |
| 32        | 340 ns    | 151 ns    | 154 ns    | Dif8  | 1.02 | 2.24 | 27 ns     |
| 64        | 694 ns    | 358 ns    | 309 ns    | Dif16 | 0.86 | 1.94 | 62 ns     |
| 256       | 3.09 µs   | 1.55 µs   | 1.81 µs   | Dif8  | 1.17 | 1.99 | 293 ns    |
| 1024      | 14.03 µs  | 8.18 µs   | 8.60 µs   | Dif8  | 1.05 | 1.72 | 1.81 µs   |
| 2048      | 29.73 µs  | 17.13 µs  | 20.15 µs  | Dif8  | 1.18 | 1.74 | 4.08 µs   |
| 4096      | 61.25 µs  | 41.70 µs  | 45.86 µs  | Dif8  | 1.10 | 1.47 | 9.53 µs   |
| 8192      | 131.52 µs | 87.01 µs  | 92.30 µs  | Dif8  | 1.06 | 1.51 | 21.94 µs  |
| 16384     | 279.74 µs | 188.98 µs | 193.55 µs | Dif8  | 1.02 | 1.48 | 50.10 µs  |
| 32768     | 589.53 µs | 432.74 µs | 449.65 µs | Dif8  | 1.04 | 1.36 | 106.30 µs |
| 65536     | 1.20 ms   | 891.76 µs | 997.65 µs | Dif8  | 1.12 | 1.35 | 237.10 µs |
| 131072    | 2.55 ms   | 1.84 ms   | 2.16 ms   | Dif8  | 1.17 | 1.39 | 525.60 µs |
| 262144    | 5.31 ms   | 4.25 ms   | 4.63 ms   | Dif8  | 1.09 | 1.25 | 1.14 ms   |
| 1048576   | 28.90 ms  | 24.27 ms  | 36.06 ms  | Dif8  | 1.49 | 1.19 | 9.81 ms   |

**Reading:** on this CPU `Dif8` is the fastest class at 13 of the 14 lengths. `Dif16` is faster
only at N = 64 (14% less time; one radix-16 stage and one radix-4 stage), within 5% of `Dif8` at
N = 32, 1024, 16384 and 32768, and 6% to 49% slower elsewhere; the largest loss is N = 2^20 (1.49x),
where every stage is radix 16. `Dif4` takes 1.2x to 2.2x the time of `Dif8`, with the gap
narrowing from 2.2x (N = 32) to 1.2x (2^20). Nothing here says what the order is on another CPU:
in the C++ benchmarks the order of `DIF4`, `DIF8` and `DIF16` changes between an Intel CPU and two
Ryzen CPUs (D12). That is the reason all three stay.


B7: the Dit4 class next to Dif4 and Dif8
----------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 0.6 to 2 during the run (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot`: every class in the same session
    (D12), in place, no scaling, no copy, median of criterion's estimate.
*   **Classes:** `Dit4` is not tiled, like `Dif4` (D14).

| N         | Dif4      | Dif8      | Dit4      | Dit4 / Dif4 | Dit4 / Dif8 |
|----------:|----------:|----------:|----------:|------------:|------------:|
| 16        | 155 ns    | 74 ns     | 127 ns    | 0.82 | 1.73 |
| 32        | 334 ns    | 136 ns    | 320 ns    | 0.96 | 2.36 |
| 64        | 702 ns    | 330 ns    | 639 ns    | 0.91 | 1.93 |
| 256       | 3.12 µs   | 1.56 µs   | 2.92 µs   | 0.94 | 1.87 |
| 1024      | 13.97 µs  | 7.88 µs   | 13.20 µs  | 0.95 | 1.68 |
| 2048      | 30.57 µs  | 16.35 µs  | 28.36 µs  | 0.93 | 1.73 |
| 4096      | 61.56 µs  | 39.08 µs  | 57.88 µs  | 0.94 | 1.48 |
| 8192      | 135.5 µs  | 84.2 µs   | 130.6 µs  | 0.96 | 1.55 |
| 16384     | 284.7 µs  | 176.8 µs  | 270.3 µs  | 0.95 | 1.53 |
| 32768     | 603.8 µs  | 415.6 µs  | 560.2 µs  | 0.93 | 1.35 |
| 65536     | 1.189 ms  | 837 µs    | 1.142 ms  | 0.96 | 1.36 |
| 131072    | 2.547 ms  | 1.745 ms  | 2.507 ms  | 0.98 | 1.44 |
| 262144    | 5.194 ms  | 3.946 ms  | 5.094 ms  | 0.98 | 1.29 |
| 1048576   | 29.03 ms  | 22.88 ms  | 28.45 ms  | 0.98 | 1.24 |

**Reading:** `Dit4` takes 2% to 18% less time than `Dif4` at every length (the largest gain at
N = 16 and 64, within noise at 2^17 to 2^20), and 1.2x to 2.4x the time of `Dif8`, which stays the
fastest class on this CPU. The twiddle multiplication before the butterfly instead of after it
is the only difference, so the gain is small. Nothing here says what the order is on another CPU.


B8: the Dit8 class next to Dif8 and Dit4
----------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 1 to 2 during the run (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif8|Dit4|Dit8)'`, in
    place, no scaling, no copy, median of criterion's estimate. The `Dif8` and `Dit4` numbers are
    of this run, so they differ a little from B6 and B7.
*   **Classes:** `Dit8` is not tiled (D15).

| N         | Dif8      | Dit4      | Dit8      | Dit8 / Dif8 | Dit8 / Dit4 |
|----------:|----------:|----------:|----------:|------------:|------------:|
| 16        | 90 ns     | 133 ns    | 74 ns     | 0.81 | 0.55 |
| 32        | 136 ns    | 328 ns    | 147 ns    | 1.08 | 0.45 |
| 64        | 353 ns    | 646 ns    | 391 ns    | 1.11 | 0.61 |
| 256       | 1.57 µs   | 3.01 µs   | 1.78 µs   | 1.14 | 0.59 |
| 1024      | 8.14 µs   | 13.62 µs  | 9.12 µs   | 1.12 | 0.67 |
| 2048      | 16.60 µs  | 29.13 µs  | 20.00 µs  | 1.20 | 0.69 |
| 4096      | 40.99 µs  | 59.97 µs  | 57.46 µs  | 1.40 | 0.96 |
| 8192      | 88.19 µs  | 130.59 µs | 106.53 µs | 1.21 | 0.82 |
| 16384     | 181.02 µs | 276.28 µs | 225.73 µs | 1.25 | 0.82 |
| 32768     | 440.94 µs | 577.60 µs | 613.11 µs | 1.39 | 1.06 |
| 65536     | 884.48 µs | 1.16 ms   | 1.22 ms   | 1.38 | 1.05 |
| 131072    | 1.82 ms   | 2.58 ms   | 2.52 ms   | 1.38 | 0.98 |
| 262144    | 4.12 ms   | 5.30 ms   | 6.26 ms   | 1.52 | 1.18 |
| 1048576   | 23.45 ms  | 30.33 ms  | 28.09 ms  | 1.20 | 0.93 |

**Reading:** `Dit8` takes 0.55 to 0.96 of the time of `Dit4` up to N = 2^14 (2^12 is 0.96, within
noise) and 0.93 to 1.18 above it. Against `Dif8` it wins only at N = 16 (0.81) and takes 1.08x to
1.52x the time elsewhere, so `Dif8` stays the fastest class on this CPU. Nothing here says what
the order is on another CPU.


B9: the Dit16 class next to Dif8, Dif16 and Dit8
------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 1.2 to 1.7 during the run (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif8|Dif16|Dit8|Dit16)'`,
    in place, no scaling, no copy, median of criterion's estimate. The other classes are of this
    run, so they differ a little from B6 to B8.
*   **Classes:** `Dit16` is not tiled (D16).

| N         | Dif8      | Dif16     | Dit8      | Dit16     | Dit16 / Dif16 | Dit16 / Dit8 | Dit16 / Dif8 |
|----------:|----------:|----------:|----------:|----------:|--------------:|-------------:|-------------:|
| 16        | 76 ns     | 95 ns     | 74 ns     | 76 ns     | 0.79 | 1.02 | 1.00 |
| 32        | 135 ns    | 163 ns    | 145 ns    | 147 ns    | 0.90 | 1.02 | 1.09 |
| 64        | 343 ns    | 329 ns    | 390 ns    | 319 ns    | 0.97 | 0.82 | 0.93 |
| 256       | 1.57 µs   | 1.88 µs   | 1.75 µs   | 1.89 µs   | 1.01 | 1.08 | 1.20 |
| 1024      | 7.98 µs   | 8.58 µs   | 8.99 µs   | 8.77 µs   | 1.02 | 0.98 | 1.10 |
| 2048      | 17.13 µs  | 20.28 µs  | 19.41 µs  | 26.75 µs  | 1.32 | 1.38 | 1.56 |
| 4096      | 40.75 µs  | 44.70 µs  | 57.73 µs  | 59.46 µs  | 1.33 | 1.03 | 1.46 |
| 8192      | 88.62 µs  | 95.45 µs  | 105.08 µs | 106.11 µs | 1.11 | 1.01 | 1.20 |
| 16384     | 187.24 µs | 201.25 µs | 229.00 µs | 227.16 µs | 1.13 | 0.99 | 1.21 |
| 32768     | 437.59 µs | 464.34 µs | 600.23 µs | 624.48 µs | 1.34 | 1.04 | 1.43 |
| 65536     | 881.54 µs | 1.01 ms   | 1.18 ms   | 1.30 ms   | 1.29 | 1.10 | 1.48 |
| 131072    | 1.79 ms   | 2.18 ms   | 2.45 ms   | 2.78 ms   | 1.28 | 1.14 | 1.56 |
| 262144    | 4.20 ms   | 4.74 ms   | 6.29 ms   | 5.99 ms   | 1.26 | 0.95 | 1.42 |
| 1048576   | 24.51 ms  | 36.78 ms  | 29.88 ms  | 39.77 ms  | 1.08 | 1.33 | 1.62 |

**Reading:** `Dit16` takes 0.79 to 0.97 of the time of `Dif16` at N = 16 to 64, and 1.01x to
1.34x the time at the other lengths (2^20: 1.08). Against `Dit8` it is mixed, 0.82 to 1.38, with
most lengths within the 5% noise. Against `Dif8` it wins only at N = 64 (0.93) and ties at
N = 16, so `Dif8` stays the fastest class on this CPU. Nothing here says what the order is on
another CPU.


B10: AVX2 `Dif4` next to scalar `Dif4` and `Dif8`
----------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 1.1 to 1.4 during the run (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif4|Dif8)'`, in place, no
    scaling, no copy, median of criterion's estimate. `Dif4-Avx2` is `Isa::Avx2`, the others are
    `Isa::Scalar`. No FMA (D17).

| N         | Dif4      | Dif4-Avx2 | Dif8      | Avx2 / Dif4 | Avx2 / Dif8 |
|----------:|----------:|----------:|----------:|------------:|------------:|
| 16        | 153 ns    | 144 ns    | 89 ns     | 0.94 | 1.63 |
| 32        | 349 ns    | 290 ns    | 156 ns    | 0.83 | 1.86 |
| 64        | 677 ns    | 517 ns    | 370 ns    | 0.76 | 1.40 |
| 256       | 3.18 µs   | 1.95 µs   | 1.56 µs   | 0.61 | 1.25 |
| 1024      | 14.41 µs  | 8.27 µs   | 8.31 µs   | 0.57 | 0.99 |
| 2048      | 30.38 µs  | 17.49 µs  | 16.54 µs  | 0.58 | 1.06 |
| 4096      | 63.29 µs  | 33.92 µs  | 41.24 µs  | 0.54 | 0.82 |
| 8192      | 137.63 µs | 73.62 µs  | 89.86 µs  | 0.53 | 0.82 |
| 16384     | 286.79 µs | 150.10 µs | 189.98 µs | 0.52 | 0.79 |
| 32768     | 606.01 µs | 316.47 µs | 431.39 µs | 0.52 | 0.73 |
| 65536     | 1.21 ms   | 614.69 µs | 889.56 µs | 0.51 | 0.69 |
| 131072    | 2.64 ms   | 1.35 ms   | 1.83 ms   | 0.51 | 0.74 |
| 262144    | 5.39 ms   | 2.82 ms   | 4.03 ms   | 0.52 | 0.70 |
| 1048576   | 29.96 ms  | 26.82 ms  | 24.39 ms  | 0.90 | 1.10 |

**Reading:** the AVX2 `Dif4` takes 0.51 to 0.61 of the scalar `Dif4` time from N = 256 to 2^18
and 0.76 to 0.94 at the shortest lengths and at 2^20 (the first stage is scalar, and 2^20 is
probably limited by memory; neither is measured). It is faster than the scalar `Dif8` from
N = 4096 to 2^18 (0.69 to 0.82) and slower or equal (0.99 to 1.86) from N = 16 to 2048 and at 2^20 (1.10). Nothing here says what
the order is on another CPU.


B11: AVX2 `Dif8` next to scalar `Dif8` and AVX2 `Dif4`
------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 1.1 to 1.5 during the run (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif4|Dif8)'`, in place, no
    scaling, no copy, median of criterion's estimate. `-Avx2` is `Isa::Avx2`, `Dif8` is
    `Isa::Scalar`. No FMA (D17).

| N         | Dif8      | Dif8-Avx2 | Dif4-Avx2 | Dif8-Avx2 / Dif8 | Dif8-Avx2 / Dif4-Avx2 |
|----------:|----------:|----------:|----------:|-----------------:|----------------------:|
| 16        | 94 ns     | 94 ns     | 141 ns    | 1.01 | 0.67 |
| 32        | 155 ns    | 133 ns    | 267 ns    | 0.86 | 0.50 |
| 64        | 380 ns    | 260 ns    | 502 ns    | 0.68 | 0.52 |
| 256       | 1.64 µs   | 1.00 µs   | 1.85 µs   | 0.61 | 0.54 |
| 1024      | 8.25 µs   | 4.39 µs   | 8.29 µs   | 0.53 | 0.53 |
| 2048      | 17.26 µs  | 8.79 µs   | 17.22 µs  | 0.51 | 0.51 |
| 4096      | 42.12 µs  | 20.15 µs  | 33.36 µs  | 0.48 | 0.60 |
| 8192      | 90.38 µs  | 46.46 µs  | 73.33 µs  | 0.51 | 0.63 |
| 16384     | 186.26 µs | 96.83 µs  | 147.63 µs | 0.52 | 0.66 |
| 32768     | 442.99 µs | 227.46 µs | 310.06 µs | 0.51 | 0.73 |
| 65536     | 887.55 µs | 466.96 µs | 608.23 µs | 0.53 | 0.77 |
| 131072    | 1.84 ms   | 917.69 µs | 1.35 ms   | 0.50 | 0.68 |
| 262144    | 4.14 ms   | 2.09 ms   | 2.72 ms   | 0.50 | 0.77 |
| 1048576   | 23.65 ms  | 19.60 ms  | 25.86 ms  | 0.83 | 0.76 |

**Reading:** the AVX2 `Dif8` takes 0.48 to 0.68 of the scalar `Dif8` time from N = 64 to 2^18
and 0.83 at 2^20, and 0.86 and 1.01 at N = 32 and 16, where the stride-1 first stage is a larger
part of the work. It takes 0.50 to 0.77 of the AVX2 `Dif4` time at every length. Nothing here says
what the order is on another CPU, or for SSE2.


B12: AVX2 `Dif16` next to scalar `Dif16` and AVX2 `Dif8`
--------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average below 1.3 at the start and in the run (a single pass, so noise of about 5% applies,
    B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif8|Dif16)'`, in place, no
    scaling, no copy, median of criterion's estimate. `-Avx2` is `Isa::Avx2`, the others are
    `Isa::Scalar`. No FMA (D17).

| N         | Dif16     | Dif16-Avx2 | Dif8      | Dif8-Avx2 | Dif16-Avx2 / Dif16 | Dif16-Avx2 / Dif8-Avx2 |
|----------:|----------:|-----------:|----------:|----------:|-------------------:|-----------------------:|
| 16        | 96 ns     | 98 ns      | 73 ns     | 75 ns     | 1.02 | 1.30 |
| 32        | 163 ns    | 162 ns     | 133 ns    | 110 ns    | 0.99 | 1.47 |
| 64        | 318 ns    | 271 ns     | 337 ns    | 228 ns    | 0.85 | 1.19 |
| 256       | 1.87 µs   | 1.28 µs    | 1.52 µs   | 887 ns    | 0.68 | 1.45 |
| 1024      | 8.48 µs   | 5.39 µs    | 7.65 µs   | 4.19 µs   | 0.64 | 1.28 |
| 2048      | 19.86 µs  | 12.34 µs   | 16.59 µs  | 8.65 µs   | 0.62 | 1.43 |
| 4096      | 44.34 µs  | 29.47 µs   | 38.85 µs  | 19.86 µs  | 0.66 | 1.48 |
| 8192      | 92.86 µs  | 62.32 µs   | 83.18 µs  | 45.14 µs  | 0.67 | 1.38 |
| 16384     | 192.30 µs | 119.76 µs  | 184.85 µs | 91.02 µs  | 0.62 | 1.32 |
| 32768     | 451.29 µs | 275.72 µs  | 425.41 µs | 225.48 µs | 0.61 | 1.22 |
| 65536     | 991.12 µs | 610.24 µs  | 862.76 µs | 460.45 µs | 0.62 | 1.33 |
| 131072    | 2.11 ms   | 1.37 ms    | 1.74 ms   | 900.40 µs | 0.65 | 1.52 |
| 262144    | 4.65 ms   | 2.88 ms    | 3.99 ms   | 2.03 ms   | 0.62 | 1.42 |
| 1048576   | 35.55 ms  | 27.89 ms   | 24.17 ms  | 19.39 ms  | 0.78 | 1.44 |

**Reading:** the AVX2 `Dif16` takes 0.61 to 0.68 of the scalar `Dif16` time from N = 256 to 2^18,
0.85 at N = 64 and 0.78 at 2^20; at N = 16 and 32 there is no difference (N = 16 is one stage of
stride 1, which is scalar). It gains less than `Dif8` does (B11) and takes 1.19x to 1.52x the
AVX2 `Dif8` time at every length. Nothing here says what the order is on another CPU.


B13: the first stage (`s = 1`) of `Dif4` and `Dif8` in AVX2
-----------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average below 1.4 (single passes, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'otfft-rs-(Dif4|Dif8)-Avx2'`, run
    before and after the change, in place, no scaling, no copy, median of criterion's estimate.
    "before" is the scalar first stage, "after" the AVX2 one; the other stages are the same.

| N         | Dif4 before | Dif4 after | after / before | Dif8 before | Dif8 after | after / before |
|----------:|------------:|-----------:|---------------:|------------:|-----------:|---------------:|
| 16        | 140 ns      | 32 ns      | 0.23 | 74 ns     | 59 ns     | 0.80 |
| 32        | 258 ns      | 78 ns      | 0.30 | 112 ns    | 77 ns     | 0.68 |
| 64        | 503 ns      | 112 ns     | 0.22 | 231 ns    | 165 ns    | 0.72 |
| 256       | 1.93 µs     | 441 ns     | 0.23 | 926 ns    | 611 ns    | 0.66 |
| 1024      | 8.13 µs     | 2.41 µs    | 0.30 | 4.33 µs   | 3.37 µs   | 0.78 |
| 2048      | 17.18 µs    | 5.69 µs    | 0.33 | 8.75 µs   | 6.62 µs   | 0.76 |
| 4096      | 32.97 µs    | 10.44 µs   | 0.32 | 20.35 µs  | 16.17 µs  | 0.79 |
| 8192      | 72.16 µs    | 25.50 µs   | 0.35 | 44.19 µs  | 40.15 µs  | 0.91 |
| 16384     | 147.72 µs   | 55.34 µs   | 0.37 | 96.33 µs  | 82.35 µs  | 0.85 |
| 32768     | 301.60 µs   | 119.90 µs  | 0.40 | 229.87 µs | 195.73 µs | 0.85 |
| 65536     | 598.33 µs   | 241.91 µs  | 0.40 | 455.85 µs | 430.67 µs | 0.94 |
| 131072    | 1.35 ms     | 630.45 µs  | 0.47 | 940.77 µs | 860.21 µs | 0.91 |
| 262144    | 2.74 ms     | 1.26 ms    | 0.46 | 2.05 ms   | 2.01 ms   | 0.98 |
| 1048576   | 26.16 ms    | 22.19 ms   | 0.85 | 19.33 ms  | 20.86 ms  | 1.08 |

**Reading:** the AVX2 `Dif4` takes 0.22 to 0.47 of its earlier time up to N = 2^18 and 0.85 at
2^20, and is now faster than the AVX2 `Dif8` at most lengths up to 2^18. The AVX2 `Dif8` takes
0.66 to 0.98 of its earlier time up to 2^18 and is **slower** from 2^19: a second harness (best
of 15, input copied before each transform, not in the repository) gave 1.05 to 1.07 at 2^19 to
2^22, and 1.08 at 2^20 above. It confirmed the `Dif4` gain at N = 16, 1024 and 65536, with finite
and with NaN data (the benchmark transforms in place without scaling, so its data overflows). Why
the scalar radix-4 first stage was so slow is not known, nor the cause of the loss at large `N`.
Writing all outputs of one butterfly before those of the next, as the C++ kernel does, was
slower still and is not kept. One CPU only.


B14: the scale applied in the last stage
----------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0, rustfft 6.4.1). Load
    average 1.1 to 2.1 during the runs (single passes, so noise of at least 5% applies).
*   **Command:** `cargo bench --bench complex_fft -- --noplot
    'complex_fwd_unitary/otfft-rs-(Dif4|Dif8)/'` before and after the change (`Scale::Unitary`,
    AVX2), and `'complex_fwd/otfft-rs-(Dif4|Dif8)-Avx2/'` after it (no scale; "before" is the
    "after" column of B13). In place, median of criterion's estimate. "before" scales in a
    separate scalar pass over the data.

| N         | Dif4 before | Dif4 after | after / before | Dif8 before | Dif8 after | after / before | Dif4 unscaled | Dif8 unscaled |
|----------:|------------:|-----------:|---------------:|------------:|-----------:|---------------:|--------------:|--------------:|
| 16        | 41 ns       | 30 ns      | 0.73 | 68 ns     | 66 ns     | 0.98 | 0.80 | 0.93 |
| 32        | 90 ns       | 102 ns     | 1.14 | 89 ns     | 79 ns     | 0.89 | 1.11 | 0.91 |
| 64        | 128 ns      | 120 ns     | 0.93 | 199 ns    | 176 ns    | 0.88 | 1.02 | 0.99 |
| 256       | 492 ns      | 427 ns     | 0.87 | 720 ns    | 599 ns    | 0.83 | 0.97 | 1.02 |
| 1024      | 2.66 µs     | 2.35 µs    | 0.88 | 3.74 µs   | 3.54 µs   | 0.95 | 0.95 | 0.97 |
| 2048      | 5.84 µs     | 5.74 µs    | 0.98 | 7.20 µs   | 6.58 µs   | 0.91 | 0.95 | 1.03 |
| 4096      | 11.07 µs    | 9.99 µs    | 0.90 | 18.33 µs  | 15.93 µs  | 0.87 | 0.98 | 1.03 |
| 8192      | 28.04 µs    | 28.00 µs   | 1.00 | 41.65 µs  | 43.11 µs  | 1.04 | 1.01 | 0.97 |
| 16384     | 58.93 µs    | 56.53 µs   | 0.96 | 84.09 µs  | 84.91 µs  | 1.01 | 0.97 | 0.96 |
| 32768     | 131.43 µs   | 124.27 µs  | 0.95 | 203.08 µs | 204.96 µs | 1.01 | 1.03 | 1.00 |
| 65536     | 258.35 µs   | 237.73 µs  | 0.92 | 437.32 µs | 438.10 µs | 1.00 | 1.01 | 0.92 |
| 131072    | 644.25 µs   | 620.03 µs  | 0.96 | 904.70 µs | 850.27 µs | 0.94 | 0.95 | 0.93 |
| 262144    | 1.32 ms     | 1.24 ms    | 0.94 | 2.19 ms   | 1.97 ms   | 0.90 | 1.01 | 0.94 |
| 1048576   | 22.70 ms    | 21.43 ms   | 0.94 | 23.02 ms  | 21.53 ms  | 0.94 | 1.00 | 0.95 |

The last two columns are unscaled time after / before.

**Reading:** a unitary transform takes 0.73 to 1.01 of the earlier time with `Dif4` and 0.83 to
1.04 with `Dif8`, except `Dif4` at N = 32 (1.14; a second harness gave 1.05 to 1.13, cause not
known). The gain is small where memory or the earlier stages dominate. A first version with the
scalar stages inlined was 6% to 33% slower than before at N = 16 and 32, also unscaled; see D21.
`Dif16` and the `Dit` classes were not measured. One CPU only.


B15: against the C++ library and RustFFT on the same machine
-----------------------------------------------------------
*   **Machine:** Ryzen 9 3900X, Linux, governor `schedutil`, one thread, load average about 1,
    2026-12-15.
*   **Code:** `otfft-rs` after D21 (rustc 1.100.0); DEWETRON/otfft `master` 2aebea7 (g++ 15.2.0,
    Release, OTFFT's own choice of backend and algorithm, which is `OTFFT` in its output); FFTW
    3.3.10 (Debian package), both programs the same library; RustFFT 6.4.1.
*   **Commands:** `cargo bench --features fftw --bench vs_fftw -- --noplot`, and in a build of the
    C++ tree with `-DOTFFT_BUILD_BENCHMARKS=ON`, `OMP_NUM_THREADS=1 otfft_bench --kinds complex
    --sizes pow2all --threads 1 --min-n 16 --max-n 4194304 --input fresh,resident`.
*   **What is timed:** both in "fresh" mode (D22): the input is copied into the buffer that the
    transform reads, then one forward unnormalised transform; the time includes the copy.
    criterion (10 samples of 3 s) here, 11 batches of 2 ms in C++; C++ buffers are aligned to 64
    bytes, ours come from `Vec`.
*   **Check of the two harnesses:** FFTW (`FFTW_MEASURE`) takes 0.89 to 1.06 of the time here
    that it takes in the C++ program (2^22 from a second run without the planning limit, which
    the first run still had).
*   **Columns:** "best" is the faster of `Dif4` and `Dif8` (AVX2) at that length. `ComplexFft::new`
    picks `Dif8`, so its ratio to C++ is the `Dif8` column divided by the C++ one.

| N        | C++ OTFFT | Dif4      | Dif8      | best / C++ | RustFFT   | best / RustFFT | FFTW (C++ program) |
|---------:|----------:|----------:|----------:|-----------:|----------:|---------------:|-------------------:|
| 16       | 15.2 ns   | 30.0 ns   | 60.3 ns   | 1.97 | 16.4 ns   | 1.83 | 21.1 ns   |
| 32       | 34.8 ns   | 76.1 ns   | 77.7 ns   | 2.19 | 35.4 ns   | 2.15 | 41.2 ns   |
| 64       | 63.0 ns   | 110.4 ns  | 173.7 ns  | 1.75 | 80.1 ns   | 1.38 | 71.4 ns   |
| 128      | 139.7 ns  | 264.9 ns  | 363.5 ns  | 1.90 | 145.1 ns  | 1.83 | 153.0 ns  |
| 256      | 325.2 ns  | 448.5 ns  | 626.3 ns  | 1.38 | 330.8 ns  | 1.36 | 306.8 ns  |
| 512      | 697.2 ns  | 1.20 µs   | 1.52 µs   | 1.72 | 837.7 ns  | 1.43 | 750.4 ns  |
| 1024     | 1.65 µs   | 2.49 µs   | 3.36 µs   | 1.50 | 1.98 µs   | 1.26 | 1.70 µs   |
| 2048     | 4.01 µs   | 5.77 µs   | 7.19 µs   | 1.44 | 4.63 µs   | 1.25 | 4.02 µs   |
| 4096     | 9.55 µs   | 10.92 µs  | 17.87 µs  | 1.14 | 10.86 µs  | 1.01 | 10.09 µs  |
| 8192     | 19.42 µs  | 28.23 µs  | 41.22 µs  | 1.45 | 22.33 µs  | 1.26 | 21.39 µs  |
| 16384    | 42.03 µs  | 59.14 µs  | 87.04 µs  | 1.41 | 50.46 µs  | 1.17 | 58.38 µs  |
| 32768    | 88.94 µs  | 129.13 µs | 210.57 µs | 1.45 | 113.95 µs | 1.13 | 124.48 µs |
| 65536    | 210.62 µs | 236.99 µs | 429.77 µs | 1.13 | 258.24 µs | 0.92 | 265.13 µs |
| 131072   | 522.85 µs | 586.73 µs | 849.53 µs | 1.12 | 565.51 µs | 1.04 | 602.08 µs |
| 262144   | 1.60 ms   | 1.34 ms   | 2.34 ms   | 0.84 | 1.47 ms   | 0.91 | 1.54 ms   |
| 524288   | 5.14 ms   | 6.73 ms   | 8.31 ms   | 1.31 | 4.20 ms   | 1.60 | 6.36 ms   |
| 1048576  | 11.06 ms  | 22.07 ms  | 22.50 ms  | 2.00 | 9.90 ms   | 2.23 | 13.91 ms  |
| 2097152  | 23.41 ms  | 53.20 ms  | 47.55 ms  | 2.03 | 22.08 ms  | 2.15 | 27.98 ms  |
| 4194304  | 50.96 ms  | 106.69 ms | 100.66 ms | 1.98 | 53.57 ms  | 1.88 | 60.40 ms  |

**Reading:** the better of the two classes takes 0.84x to 2.19x the C++ time: 1.1x to 1.5x for
most lengths from 1024 to 2^19, about 2x at the shortest lengths and from 2^20. The default,
`Dif8`, takes 1.5x to 4.0x the C++ time and 1.5x to 3.7x the RustFFT time. `Dif4` is faster than
`Dif8` at every length up to 2^19, about equal at 2^20 and slower at 2^21 and 2^22. Resident
input was not compared. One run per program, one CPU.


B16: `Avx2Fma` next to `Avx2`
-----------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). Load average 1.1 to 1.4
    (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot
    'complex_fwd/otfft-rs-(Dif4|Dif8)-Avx2(Fma)?/'`, one run with both instruction sets, in place,
    no scaling, no copy, median of criterion's estimate.
*   **Also:** a second harness (best of 40 alternating runs, not in the repository) timed the same
    two builds of the stages at N = 16 to 2^20 and found 0.94 to 1.03 of the time without FMA.
    The error against a compensated direct sum, `Dif4`, is the same with and without FMA at
    N = 64 and 1024 (2.4e-16, 1.3e-16) and 1.91e-15 against 1.94e-15 at N = 16384.

| N         | Dif4 Avx2 | Dif4 Avx2Fma | Fma / plain | Dif8 Avx2 | Dif8 Avx2Fma | Fma / plain |
|----------:|----------:|-------------:|------------:|----------:|-------------:|------------:|
| 16        | 26 ns | 26 ns | 1.00 | 52 ns | 51 ns | 0.99 |
| 32        | 69 ns | 68 ns | 0.99 | 70 ns | 70 ns | 0.99 |
| 64        | 106 ns | 104 ns | 0.98 | 163 ns | 160 ns | 0.98 |
| 256       | 411 ns | 391 ns | 0.95 | 639 ns | 596 ns | 0.93 |
| 1024      | 2.21 µs | 2.20 µs | 1.00 | 3.15 µs | 3.16 µs | 1.01 |
| 2048      | 5.64 µs | 5.38 µs | 0.95 | 6.57 µs | 6.65 µs | 1.01 |
| 4096      | 10.14 µs | 9.48 µs | 0.93 | 16.64 µs | 16.47 µs | 0.99 |
| 8192      | 25.44 µs | 24.48 µs | 0.96 | 38.97 µs | 37.90 µs | 0.97 |
| 16384     | 55.09 µs | 51.04 µs | 0.93 | 80.02 µs | 79.38 µs | 0.99 |
| 32768     | 121.17 µs | 109.97 µs | 0.91 | 196.62 µs | 194.04 µs | 0.99 |
| 65536     | 230.69 µs | 222.70 µs | 0.97 | 416.32 µs | 406.06 µs | 0.98 |
| 131072    | 593.00 µs | 577.10 µs | 0.97 | 819.72 µs | 800.95 µs | 0.98 |
| 262144    | 1.24 ms | 1.18 ms | 0.95 | 1.98 ms | 1.90 ms | 0.96 |
| 1048576   | 20.97 ms | 21.06 ms | 1.00 | 20.24 ms | 20.04 ms | 0.99 |

**Reading:** time of `Avx2Fma` over time of `Avx2`: `Dif4`: 0.91 to 1.00 (10 of 14 lengths within the noise of 5%); `Dif8`: 0.93 to 1.01 (13 of 14). The medians are 0.97 and 0.99, and the ratio is
0.99 or lower at 11 of 14 lengths for `Dif4` and 12 of 14 for `Dif8` (never above 1.01). So the fused
multiply-add gives a small gain on this CPU, up to 9% for `Dif4` and about 1% to 2% for `Dif8`, each
length near the noise of one run. The C++ library measured 5% to 7%
over all sizes on an Intel CPU (its D21); not measured here. One CPU only.


B17: AVX2 `Dit4` next to scalar `Dit4` and AVX2 `Dif4`
-------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). Load average 0.9 to 1.3
    (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot
    'complex_fwd/otfft-rs-(Dit4|Dif4)(-Avx2)?/'`, in place, no scaling, no copy, median of
    criterion's estimate. `-Avx2` is `Isa::Avx2`, the other `Dit4` column is `Isa::Scalar`.

| N         | Dit4 scalar | Dit4-Avx2 | Avx2 / scalar | Dif4-Avx2 | Dit4-Avx2 / Dif4-Avx2 |
|----------:|------------:|----------:|--------------:|----------:|----------------------:|
| 16        | 140 ns | 29 ns | 0.21 | 26 ns | 1.11 |
| 32        | 334 ns | 76 ns | 0.23 | 69 ns | 1.09 |
| 64        | 672 ns | 108 ns | 0.16 | 105 ns | 1.02 |
| 256       | 3.04 µs | 429 ns | 0.14 | 411 ns | 1.04 |
| 1024      | 14.35 µs | 2.45 µs | 0.17 | 2.36 µs | 1.04 |
| 2048      | 29.01 µs | 5.12 µs | 0.18 | 5.35 µs | 0.96 |
| 4096      | 60.22 µs | 10.34 µs | 0.17 | 10.02 µs | 1.03 |
| 8192      | 132.72 µs | 26.27 µs | 0.20 | 25.64 µs | 1.02 |
| 16384     | 276.63 µs | 55.62 µs | 0.20 | 51.46 µs | 1.08 |
| 32768     | 573.55 µs | 129.13 µs | 0.23 | 120.79 µs | 1.07 |
| 65536     | 1.17 ms | 238.51 µs | 0.20 | 240.41 µs | 0.99 |
| 131072    | 2.59 ms | 605.96 µs | 0.23 | 587.33 µs | 1.03 |
| 262144    | 5.40 ms | 1.29 ms | 0.24 | 1.25 ms | 1.03 |
| 1048576   | 30.21 ms | 21.62 ms | 0.72 | 21.58 ms | 1.00 |

**Reading:** the AVX2 `Dit4` takes 0.14 to 0.72 of the scalar `Dit4` time, and 0.96 to 1.11 of the
time of the AVX2 `Dif4`. Nothing here says what the order is on another CPU. One CPU only.


B18: AVX2 `Dit8` next to scalar `Dit8`, AVX2 `Dif8` and AVX2 `Dit4`
-------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). Load average about 1
    (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot
    'complex_fwd/otfft-rs-(Dit8(-Avx2)?|Dif8-Avx2|Dit4-Avx2)/'`, in place, no scaling, no copy,
    median of criterion's estimate. `-Avx2` is `Isa::Avx2`, the first `Dit8` column is `Isa::Scalar`.

| N         | Dit8 scalar | Dit8-Avx2 | Avx2 / scalar | Dif8-Avx2 | Dit8-Avx2 / Dif8-Avx2 | Dit4-Avx2 | Dit8-Avx2 / Dit4-Avx2 |
|----------:|------------:|----------:|--------------:|----------:|----------------------:|----------:|----------------------:|
| 16        | 76 ns | 44 ns | 0.58 | 53 ns | 0.83 | 30 ns | 1.46 |
| 32        | 161 ns | 68 ns | 0.42 | 69 ns | 0.98 | 75 ns | 0.91 |
| 64        | 377 ns | 148 ns | 0.39 | 160 ns | 0.92 | 108 ns | 1.38 |
| 256       | 1.72 µs | 598 ns | 0.35 | 619 ns | 0.96 | 436 ns | 1.37 |
| 1024      | 8.86 µs | 2.95 µs | 0.33 | 3.21 µs | 0.92 | 2.51 µs | 1.17 |
| 2048      | 19.18 µs | 7.36 µs | 0.38 | 6.53 µs | 1.13 | 5.34 µs | 1.38 |
| 4096      | 56.62 µs | 27.44 µs | 0.48 | 16.18 µs | 1.70 | 10.00 µs | 2.74 |
| 8192      | 103.64 µs | 47.55 µs | 0.46 | 39.16 µs | 1.21 | 26.90 µs | 1.77 |
| 16384     | 220.84 µs | 99.12 µs | 0.45 | 83.35 µs | 1.19 | 56.38 µs | 1.76 |
| 32768     | 600.64 µs | 309.23 µs | 0.51 | 199.66 µs | 1.55 | 124.46 µs | 2.48 |
| 65536     | 1.18 ms | 575.41 µs | 0.49 | 415.89 µs | 1.38 | 243.01 µs | 2.37 |
| 131072    | 2.42 ms | 1.17 ms | 0.48 | 822.08 µs | 1.43 | 580.10 µs | 2.02 |
| 262144    | 5.91 ms | 3.30 ms | 0.56 | 1.96 ms | 1.69 | 1.25 ms | 2.64 |
| 1048576   | 27.93 ms | 21.81 ms | 0.78 | 20.38 ms | 1.07 | 21.66 ms | 1.01 |

**Reading:** the AVX2 `Dit8` takes 0.33 to 0.78 of the scalar `Dit8` time, 0.83 to 1.70 of the time of the
AVX2 `Dif8` and 0.91 to 2.74 of the time of the AVX2 `Dit4`. From N = 2048 it is slower than both (1.1x to 1.7x
the `Dif8` time, 1.4x to 2.7x the `Dit4` time, except at 2^20, where all three are within 7%); that the stage is not tiled
(D15, unlike the `Dif8` stage) may be the reason, which is not tested. Nothing here says what the order is on another CPU.
One CPU only.


B19: AVX2 `Dit16` next to scalar `Dit16`, AVX2 `Dif16` and AVX2 `Dit8`
---------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). Load average about 1
    (a single pass, so noise of about 5% applies, B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot
    'complex_fwd/otfft-rs-(Dit16(-Avx2)?|Dif16-Avx2|Dit8-Avx2)/'`, in place, no scaling, no copy,
    median of criterion's estimate. `-Avx2` is `Isa::Avx2`, the first `Dit16` column is `Isa::Scalar`.

| N         | Dit16 scalar | Dit16-Avx2 | Avx2 / scalar | Dif16-Avx2 | Dit16-Avx2 / Dif16-Avx2 | Dit8-Avx2 | Dit16-Avx2 / Dit8-Avx2 |
|----------:|-------------:|-----------:|--------------:|-----------:|------------------------:|----------:|-----------------------:|
| 16        | 78 ns | 78 ns | 1.00 | 111 ns | 0.71 | 46 ns | 1.70 |
| 32        | 177 ns | 106 ns | 0.60 | 199 ns | 0.53 | 70 ns | 1.52 |
| 64        | 337 ns | 179 ns | 0.53 | 304 ns | 0.59 | 144 ns | 1.24 |
| 256       | 1.82 µs | 761 ns | 0.42 | 1.32 µs | 0.58 | 597 ns | 1.27 |
| 1024      | 8.59 µs | 3.47 µs | 0.40 | 5.37 µs | 0.65 | 3.01 µs | 1.15 |
| 2048      | 25.72 µs | 14.05 µs | 0.55 | 13.13 µs | 1.07 | 7.18 µs | 1.96 |
| 4096      | 56.70 µs | 42.05 µs | 0.74 | 30.58 µs | 1.38 | 27.15 µs | 1.55 |
| 8192      | 106.96 µs | 63.77 µs | 0.60 | 63.10 µs | 1.01 | 49.33 µs | 1.29 |
| 16384     | 233.86 µs | 129.95 µs | 0.56 | 126.76 µs | 1.03 | 98.13 µs | 1.32 |
| 32768     | 610.79 µs | 367.80 µs | 0.60 | 288.52 µs | 1.27 | 306.61 µs | 1.20 |
| 65536     | 1.27 ms | 896.08 µs | 0.71 | 592.35 µs | 1.51 | 567.90 µs | 1.58 |
| 131072    | 2.77 ms | 1.95 ms | 0.70 | 1.33 ms | 1.46 | 1.18 ms | 1.66 |
| 262144    | 5.88 ms | 3.99 ms | 0.68 | 2.88 ms | 1.39 | 3.27 ms | 1.22 |
| 1048576   | 38.70 ms | 29.74 ms | 0.77 | 26.54 ms | 1.12 | 22.55 ms | 1.32 |

**Reading:** the AVX2 `Dit16` takes 0.40 to 1.00 of the scalar `Dit16` time, 0.53 to 1.51 of the time of the
AVX2 `Dif16` and 1.15 to 1.96 of the time of the AVX2 `Dit8`. Nothing here says what the order is on
another CPU. One CPU only.


B20: SSE2 `Dif4` next to scalar `Dif4`, AVX2 `Dif4` and scalar `Dif8`
------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dif4(-Sse2|-Avx2)?|Dif8)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the columns without suffix are `Isa::Scalar`.

| N         | Dif4 scalar | Dif4-Sse2 | Sse2 / scalar | Dif4-Avx2 | Sse2 / Avx2 | Dif8 scalar | Sse2 / Dif8 scalar |
|----------:|------------:|----------:|--------------:|----------:|------------:|------------:|-------------------:|
| 16        | 133 ns | 57 ns | 0.42 | 28 ns | 1.99 | 75 ns | 0.75 |
| 32        | 330 ns | 110 ns | 0.33 | 70 ns | 1.57 | 134 ns | 0.82 |
| 64        | 656 ns | 184 ns | 0.28 | 110 ns | 1.68 | 369 ns | 0.50 |
| 256       | 3.08 µs | 800 ns | 0.26 | 399 ns | 2.01 | 1.58 µs | 0.51 |
| 1024      | 14.06 µs | 4.14 µs | 0.29 | 2.29 µs | 1.81 | 8.09 µs | 0.51 |
| 2048      | 29.98 µs | 9.12 µs | 0.30 | 5.44 µs | 1.68 | 17.55 µs | 0.52 |
| 4096      | 60.22 µs | 17.78 µs | 0.30 | 9.71 µs | 1.83 | 40.98 µs | 0.43 |
| 8192      | 133.49 µs | 44.30 µs | 0.33 | 25.66 µs | 1.73 | 89.75 µs | 0.49 |
| 16384     | 277.54 µs | 88.13 µs | 0.32 | 53.84 µs | 1.64 | 188.11 µs | 0.47 |
| 32768     | 590.08 µs | 196.69 µs | 0.33 | 115.20 µs | 1.71 | 437.46 µs | 0.45 |
| 65536     | 1.19 ms | 399.79 µs | 0.34 | 233.35 µs | 1.71 | 887.70 µs | 0.45 |
| 131072    | 2.57 ms | 939.57 µs | 0.37 | 589.31 µs | 1.59 | 1.86 ms | 0.50 |
| 262144    | 5.20 ms | 1.93 ms | 0.37 | 1.25 ms | 1.54 | 4.15 ms | 0.46 |
| 1048576   | 29.55 ms | 21.35 ms | 0.72 | 21.42 ms | 1.00 | 23.76 ms | 0.90 |

**Reading:** the SSE2 `Dif4` takes 0.26 to 0.72 of the scalar `Dif4` time, 1.00 to 2.01 of the AVX2
`Dif4` time (about 1.5 to 2.0 up to 2^18, 1.0 at 2^20) and 0.43 to 0.90 of the time of the scalar `Dif8`, the
class that `new` picks without AVX2 (D23). So on this CPU an SSE2 plan with `Dif4` would be faster than
the scalar default; `detect()` does not choose it yet (D28). One CPU only; no CPU without AVX2 was measured.


B21: SSE2 `Dif8` next to scalar `Dif8`, AVX2 `Dif8` and SSE2 `Dif4`
-----------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dif8(-Sse2|-Avx2)?|Dif4-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the column without suffix is `Isa::Scalar`.

| N         | Dif8 scalar | Dif8-Sse2 | Sse2 / scalar | Dif8-Avx2 | Sse2 / Avx2 | Dif4-Sse2 | Dif8-Sse2 / Dif4-Sse2 |
|----------:|------------:|----------:|--------------:|----------:|------------:|----------:|----------------------:|
| 16        | 77 ns | 62 ns | 0.81 | 52 ns | 1.19 | 41 ns | 1.53 |
| 32        | 136 ns | 92 ns | 0.68 | 71 ns | 1.30 | 99 ns | 0.93 |
| 64        | 358 ns | 248 ns | 0.70 | 161 ns | 1.54 | 179 ns | 1.39 |
| 256       | 1.57 µs | 985 ns | 0.63 | 590 ns | 1.67 | 786 ns | 1.25 |
| 1024      | 8.12 µs | 5.50 µs | 0.68 | 3.24 µs | 1.70 | 4.08 µs | 1.35 |
| 2048      | 16.93 µs | 11.05 µs | 0.65 | 6.55 µs | 1.69 | 9.01 µs | 1.23 |
| 4096      | 41.64 µs | 27.99 µs | 0.67 | 16.12 µs | 1.74 | 17.34 µs | 1.61 |
| 8192      | 87.72 µs | 59.88 µs | 0.68 | 39.51 µs | 1.52 | 41.86 µs | 1.43 |
| 16384     | 184.48 µs | 121.89 µs | 0.66 | 76.47 µs | 1.59 | 91.70 µs | 1.33 |
| 32768     | 436.36 µs | 293.50 µs | 0.67 | 190.49 µs | 1.54 | 195.65 µs | 1.50 |
| 65536     | 877.34 µs | 599.88 µs | 0.68 | 398.37 µs | 1.51 | 397.11 µs | 1.51 |
| 131072    | 1.82 ms | 1.24 ms | 0.68 | 835.58 µs | 1.49 | 914.22 µs | 1.36 |
| 262144    | 4.15 ms | 2.90 ms | 0.70 | 1.88 ms | 1.54 | 1.84 ms | 1.58 |
| 1048576   | 23.32 ms | 21.21 ms | 0.91 | 19.84 ms | 1.07 | 21.89 ms | 0.97 |

**Reading:** the SSE2 `Dif8` takes 0.63 to 0.91 of the scalar `Dif8` time (0.91 at 2^20, about 0.65 to 0.70 before), 1.07 to 1.74
of the AVX2 `Dif8` time and 0.93 to 1.61 of the SSE2 `Dif4` time: `Dif4` is the faster class with SSE2 at all lengths
but N=32 and 2^20 (0.93 and 0.97). The gain over the scalar stage is smaller than that of `Dif4` (B20,
0.26 to 0.72); the scalar `radix8_stage` is the faster one of the two scalar stages (B6), so there is less to win. One CPU only.


B22: SSE2 `Dif16` next to scalar `Dif16`, AVX2 `Dif16`, SSE2 `Dif4` and SSE2 `Dif8`
-------------------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dif16(-Sse2|-Avx2)?|Dif4-Sse2|Dif8-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the column without suffix is `Isa::Scalar`.

| N         | Dif16 scalar | Dif16-Sse2 | Sse2 / scalar | Dif16-Avx2 | Sse2 / Avx2 | Dif4-Sse2 | Dif16 / Dif4 | Dif8-Sse2 | Dif16 / Dif8 |
|----------:|-------------:|-----------:|--------------:|-----------:|------------:|----------:|-------------:|----------:|-------------:|
| 16        | 120 ns | 80 ns | 0.67 | 116 ns | 0.69 | 54 ns | 1.50 | 62 ns | 1.29 |
| 32        | 192 ns | 124 ns | 0.65 | 191 ns | 0.65 | 118 ns | 1.05 | 93 ns | 1.34 |
| 64        | 337 ns | 206 ns | 0.61 | 289 ns | 0.71 | 190 ns | 1.08 | 244 ns | 0.85 |
| 256       | 1.90 µs | 1.25 µs | 0.66 | 1.32 µs | 0.95 | 798 ns | 1.57 | 993 ns | 1.26 |
| 1024      | 8.93 µs | 5.69 µs | 0.64 | 5.62 µs | 1.01 | 4.02 µs | 1.42 | 5.37 µs | 1.06 |
| 2048      | 20.90 µs | 14.06 µs | 0.67 | 13.06 µs | 1.08 | 9.22 µs | 1.52 | 11.08 µs | 1.27 |
| 4096      | 47.45 µs | 33.15 µs | 0.70 | 30.49 µs | 1.09 | 18.16 µs | 1.83 | 28.00 µs | 1.18 |
| 8192      | 95.55 µs | 68.91 µs | 0.72 | 61.23 µs | 1.13 | 42.48 µs | 1.62 | 61.04 µs | 1.13 |
| 16384     | 205.43 µs | 137.10 µs | 0.67 | 124.90 µs | 1.10 | 88.51 µs | 1.55 | 128.90 µs | 1.06 |
| 32768     | 468.26 µs | 322.32 µs | 0.69 | 276.90 µs | 1.16 | 196.48 µs | 1.64 | 307.71 µs | 1.05 |
| 65536     | 995.89 µs | 713.27 µs | 0.72 | 637.50 µs | 1.12 | 380.73 µs | 1.87 | 607.79 µs | 1.17 |
| 131072    | 2.21 ms | 1.52 ms | 0.69 | 1.34 ms | 1.13 | 968.95 µs | 1.56 | 1.22 ms | 1.24 |
| 262144    | 4.76 ms | 3.13 ms | 0.66 | 2.97 ms | 1.05 | 1.94 ms | 1.62 | 2.96 ms | 1.06 |
| 1048576   | 36.67 ms | 24.05 ms | 0.66 | 27.68 ms | 0.87 | 21.57 ms | 1.11 | 21.28 ms | 1.13 |

**Reading:** the SSE2 `Dif16` takes 0.61 to 0.72 of the scalar `Dif16` time, 0.65 to 1.16 of the AVX2 `Dif16` time, 1.05 to 1.87
of the SSE2 `Dif4` time and 0.85 to 1.34 of the SSE2 `Dif8` time. One CPU only.


B23: SSE2 `Dit4` next to scalar `Dit4`, AVX2 `Dit4` and SSE2 `Dif4`
------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dit4(-Sse2|-Avx2)?|Dif4-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the column without suffix is `Isa::Scalar`.

| N         | Dit4 scalar | Dit4-Sse2 | Sse2 / scalar | Dit4-Avx2 | Sse2 / Avx2 | Dif4-Sse2 | Dit4 / Dif4 |
|----------:|------------:|----------:|--------------:|----------:|------------:|----------:|------------:|
| 16        | 144 ns | 39 ns | 0.27 | 31 ns | 1.26 | 41 ns | 0.96 |
| 32        | 351 ns | 100 ns | 0.28 | 74 ns | 1.34 | 101 ns | 0.99 |
| 64        | 677 ns | 190 ns | 0.28 | 110 ns | 1.73 | 180 ns | 1.06 |
| 256       | 3.10 µs | 779 ns | 0.25 | 433 ns | 1.80 | 804 ns | 0.97 |
| 1024      | 14.20 µs | 4.09 µs | 0.29 | 2.50 µs | 1.64 | 4.09 µs | 1.00 |
| 2048      | 29.78 µs | 8.68 µs | 0.29 | 5.36 µs | 1.62 | 9.24 µs | 0.94 |
| 4096      | 61.67 µs | 16.82 µs | 0.27 | 10.43 µs | 1.61 | 18.23 µs | 0.92 |
| 8192      | 131.27 µs | 41.97 µs | 0.32 | 25.82 µs | 1.63 | 42.26 µs | 0.99 |
| 16384     | 277.25 µs | 87.77 µs | 0.32 | 59.15 µs | 1.48 | 89.58 µs | 0.98 |
| 32768     | 583.56 µs | 195.72 µs | 0.34 | 122.98 µs | 1.59 | 198.85 µs | 0.98 |
| 65536     | 1.20 ms | 396.99 µs | 0.33 | 257.76 µs | 1.54 | 404.60 µs | 0.98 |
| 131072    | 2.55 ms | 938.37 µs | 0.37 | 598.32 µs | 1.57 | 949.83 µs | 0.99 |
| 262144    | 5.43 ms | 1.98 ms | 0.37 | 1.39 ms | 1.43 | 1.95 ms | 1.01 |
| 1048576   | 30.67 ms | 23.02 ms | 0.75 | 21.86 ms | 1.05 | 22.08 ms | 1.04 |

**Reading:** the SSE2 `Dit4` takes 0.25 to 0.75 of the scalar `Dit4` time, 1.05 to 1.80 of the AVX2 `Dit4` time and 0.92 to 1.06
of the SSE2 `Dif4` time. One CPU only.


B24: SSE2 `Dit8` next to scalar `Dit8`, AVX2 `Dit8` and SSE2 `Dit4`
------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dit8(-Sse2|-Avx2)?|Dit4-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the column without suffix is `Isa::Scalar`.

| N         | Dit8 scalar | Dit8-Sse2 | Sse2 / scalar | Dit8-Avx2 | Sse2 / Avx2 | Dit4-Sse2 | Dit8 / Dit4 |
|----------:|------------:|----------:|--------------:|----------:|------------:|----------:|------------:|
| 16        | 78 ns | 53 ns | 0.68 | 47 ns | 1.14 | 40 ns | 1.34 |
| 32        | 151 ns | 84 ns | 0.56 | 72 ns | 1.17 | 100 ns | 0.84 |
| 64        | 382 ns | 201 ns | 0.53 | 147 ns | 1.37 | 176 ns | 1.14 |
| 256       | 1.77 µs | 890 ns | 0.50 | 619 ns | 1.44 | 798 ns | 1.12 |
| 1024      | 8.87 µs | 4.26 µs | 0.48 | 2.95 µs | 1.45 | 4.03 µs | 1.06 |
| 2048      | 19.49 µs | 9.95 µs | 0.51 | 6.70 µs | 1.49 | 8.73 µs | 1.14 |
| 4096      | 56.40 µs | 49.76 µs | 0.88 | 28.61 µs | 1.74 | 17.53 µs | 2.84 |
| 8192      | 101.97 µs | 71.55 µs | 0.70 | 44.56 µs | 1.61 | 43.23 µs | 1.66 |
| 16384     | 218.03 µs | 141.14 µs | 0.65 | 93.01 µs | 1.52 | 88.29 µs | 1.60 |
| 32768     | 596.37 µs | 494.56 µs | 0.83 | 299.36 µs | 1.65 | 191.22 µs | 2.59 |
| 65536     | 1.16 ms | 942.95 µs | 0.82 | 583.64 µs | 1.62 | 410.79 µs | 2.30 |
| 131072    | 2.42 ms | 1.98 ms | 0.82 | 1.16 ms | 1.70 | 963.18 µs | 2.06 |
| 262144    | 5.95 ms | 5.54 ms | 0.93 | 3.28 ms | 1.69 | 2.02 ms | 2.75 |
| 1048576   | 28.05 ms | 26.65 ms | 0.95 | 22.17 ms | 1.20 | 22.77 ms | 1.17 |

**Reading:** the SSE2 `Dit8` takes 0.48 to 0.95 of the scalar `Dit8` time, 1.14 to 1.74 of the AVX2 `Dit8` time and 0.84 to 2.84
of the SSE2 `Dit4` time. The gain over the scalar `Dit8` is smallest at N=4096 and from 2^15 (0.82 to 0.95), where
the SSE2 `Dit8` is 2.1 to 2.8 times the time of the SSE2 `Dit4`; the AVX2 `Dit8` slows down the same way (B18). The stage is
not tiled; whether the power-of-two distance of its eight streams is the cause was not tested. One CPU only.


B25: SSE2 `Dit16` next to scalar `Dit16`, AVX2 `Dit16`, SSE2 `Dit4` and SSE2 `Dit8`
-------------------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dit16(-Sse2|-Avx2)?|Dit4-Sse2|Dit8-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. `-Sse2` is `Isa::Sse2`,
    `-Avx2` is `Isa::Avx2`, the column without suffix is `Isa::Scalar`.

| N         | Dit16 scalar | Dit16-Sse2 | Sse2 / scalar | Dit16-Avx2 | Sse2 / Avx2 | Dit4-Sse2 | Dit16 / Dit4 | Dit8-Sse2 | Dit16 / Dit8 |
|----------:|-------------:|-----------:|--------------:|-----------:|------------:|----------:|-------------:|----------:|-------------:|
| 16        | 77 ns | 57 ns | 0.74 | 77 ns | 0.74 | 40 ns | 1.45 | 53 ns | 1.08 |
| 32        | 148 ns | 117 ns | 0.79 | 91 ns | 1.29 | 103 ns | 1.14 | 82 ns | 1.43 |
| 64        | 319 ns | 197 ns | 0.62 | 156 ns | 1.26 | 180 ns | 1.10 | 201 ns | 0.98 |
| 256       | 1.82 µs | 888 ns | 0.49 | 764 ns | 1.16 | 785 ns | 1.13 | 849 ns | 1.05 |
| 1024      | 8.68 µs | 4.31 µs | 0.50 | 3.67 µs | 1.17 | 4.01 µs | 1.08 | 4.29 µs | 1.01 |
| 2048      | 26.12 µs | 21.64 µs | 0.83 | 15.54 µs | 1.39 | 8.86 µs | 2.44 | 11.89 µs | 1.82 |
| 4096      | 57.50 µs | 69.92 µs | 1.22 | 46.86 µs | 1.49 | 17.16 µs | 4.07 | 50.47 µs | 1.39 |
| 8192      | 106.89 µs | 96.01 µs | 0.90 | 63.59 µs | 1.51 | 41.94 µs | 2.29 | 71.58 µs | 1.34 |
| 16384     | 226.89 µs | 194.31 µs | 0.86 | 134.60 µs | 1.44 | 94.50 µs | 2.06 | 150.74 µs | 1.29 |
| 32768     | 610.01 µs | 603.55 µs | 0.99 | 366.13 µs | 1.65 | 190.75 µs | 3.16 | 497.02 µs | 1.21 |
| 65536     | 1.26 ms | 1.52 ms | 1.21 | 917.69 µs | 1.66 | 399.54 µs | 3.82 | 964.84 µs | 1.58 |
| 131072    | 2.74 ms | 3.12 ms | 1.14 | 1.89 ms | 1.65 | 964.58 µs | 3.24 | 1.94 ms | 1.61 |
| 262144    | 5.64 ms | 6.37 ms | 1.13 | 3.96 ms | 1.61 | 2.05 ms | 3.10 | 5.67 ms | 1.12 |
| 1048576   | 37.96 ms | 40.15 ms | 1.06 | 30.39 ms | 1.32 | 22.85 ms | 1.76 | 26.00 ms | 1.54 |

**Reading:** the SSE2 `Dit16` takes 0.49 to 1.22 of the scalar `Dit16` time, 0.74 to 1.66 of the AVX2 `Dit16` time, 1.08 to 4.07
of the SSE2 `Dit4` time and 0.98 to 1.82 of the SSE2 `Dit8` time. The SSE2 `Dit16` is slower than the scalar one (1.06 to 1.22) at N=4096 and from 2^16 up, and
2.1 to 4.1 times the SSE2 `Dit4` from N=2048. The stage is not tiled, and 16 values per butterfly with the twiddle
factors exceed the 16 `xmm` registers; neither was tested as the cause (as for the AVX2 form, B19). One CPU only.


B26: the six classes with SSE2, to choose the default class
-----------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0). A single pass, so noise of
    about 5% applies (B3, B4).
*   **Command:** `cargo bench --bench complex_fft -- --noplot 'complex_fwd/otfft-rs-(Dif8|Dif4-Sse2|Dif8-Sse2|Dif16-Sse2|Dit4-Sse2|Dit8-Sse2|Dit16-Sse2)/'`,
    in place, no scaling, no copy, median of criterion's estimate. Every `-Sse2` column is the time
    of that class with `Isa::Sse2` divided by that of `Dif4` with `Isa::Sse2`; the last two are
    the scalar `Dif8` (the default class without SIMD, D23) and its time divided by that of the SSE2 `Dif4`.

| N         | Dif4-Sse2 | Dif8 / Dif4 | Dif16 / Dif4 | Dit4 / Dif4 | Dit8 / Dif4 | Dit16 / Dif4 | Dif8 scalar | scalar Dif8 / Dif4-Sse2 |
|----------:|----------:|------------:|-------------:|------------:|------------:|-------------:|------------:|------------------------:|
| 16        | 41 ns | 1.53 | 2.07 | 0.96 | 1.32 | 1.51 | 77 ns | 1.89 |
| 32        | 101 ns | 0.91 | 1.35 | 0.99 | 0.82 | 1.35 | 136 ns | 1.35 |
| 64        | 184 ns | 1.31 | 1.19 | 0.96 | 1.07 | 1.16 | 362 ns | 1.97 |
| 256       | 783 ns | 1.30 | 1.67 | 1.00 | 1.11 | 1.15 | 1.60 µs | 2.04 |
| 1024      | 4.09 µs | 1.30 | 1.41 | 0.98 | 1.06 | 1.05 | 8.30 µs | 2.03 |
| 2048      | 8.98 µs | 1.23 | 1.57 | 0.96 | 1.11 | 2.36 | 17.34 µs | 1.93 |
| 4096      | 18.11 µs | 1.52 | 1.84 | 0.96 | 2.68 | 4.09 | 41.84 µs | 2.31 |
| 8192      | 42.86 µs | 1.44 | 1.59 | 1.00 | 1.67 | 2.32 | 89.38 µs | 2.09 |
| 16384     | 89.13 µs | 1.41 | 1.56 | 1.02 | 1.61 | 2.28 | 191.02 µs | 2.14 |
| 32768     | 198.29 µs | 1.52 | 1.61 | 0.96 | 2.50 | 3.11 | 443.47 µs | 2.24 |
| 65536     | 400.86 µs | 1.55 | 1.82 | 1.01 | 2.39 | 3.81 | 898.71 µs | 2.24 |
| 131072    | 902.07 µs | 1.34 | 1.70 | 1.06 | 2.11 | 3.58 | 1.85 ms | 2.05 |
| 262144    | 1.85 ms | 1.56 | 1.71 | 1.04 | 3.02 | 3.58 | 4.25 ms | 2.30 |
| 1048576   | 22.25 ms | 0.91 | 1.11 | 1.03 | 1.17 | 1.95 | 23.41 ms | 1.05 |

**Reading:** `Dif4` is the fastest SSE2 class or within 6% of it (`Dit4` is the same speed, 0.96 to 1.06)
at every length except N=32, where `Dit8` takes 0.82 and `Dif8` 0.91 of its time, and 2^20, where `Dif8`
takes 0.91. The SSE2 `Dif4` takes 0.43 to 0.95 of the time of the scalar `Dif8`. This is the rule of AVX2
(D23, B15): `Dif4` up to 2^19, `Dif8` above. One CPU only; no CPU without AVX2 was measured.


B27: the real FFT against `realfft`, scalar split
-------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0; `realfft` 3.5.1, as in
    `Cargo.lock`). A single pass, so noise of about 5% applies (B3, B4). The load average was 0.1.
*   **Command:** `cargo bench --bench real_fft -- --noplot`, out of place, no scaling, median of
    criterion's estimate. `otfft-rs` is `RealFft::fwd0` and `inv` (`Isa::detect()`, so `Isa::Avx2`
    and `Dif4` up to N/2 = 2^19; the split step is scalar, D41), `realfft` is its forward and inverse
    plan with `process_with_scratch`. The outputs differ: `otfft-rs` writes all N bins, `realfft` the
    first N/2 + 1, so `otfft-rs` also writes the mirror half (and its inverse reads it). The inverse destroys its input in both and the benchmark does not restore it (the values
    grow; the time does not change, as in B1), except for the imaginary parts of bins 0 and N/2.

| N         | fwd otfft-rs | fwd realfft | otfft-rs / realfft | inv otfft-rs | inv realfft | otfft-rs / realfft |
|----------:|-------------:|------------:|-------------------:|-------------:|------------:|-------------------:|
| 16        | 52 ns | 19 ns | 2.76 | 53 ns | 23 ns | 2.31 |
| 32        | 77 ns | 35 ns | 2.21 | 82 ns | 36 ns | 2.27 |
| 64        | 158 ns | 64 ns | 2.46 | 176 ns | 67 ns | 2.64 |
| 256       | 550 ns | 261 ns | 2.11 | 562 ns | 271 ns | 2.07 |
| 1024      | 2.38 µs | 1.32 µs | 1.80 | 2.28 µs | 1.28 µs | 1.78 |
| 2048      | 4.63 µs | 2.85 µs | 1.62 | 4.61 µs | 2.93 µs | 1.58 |
| 4096      | 9.89 µs | 6.29 µs | 1.57 | 9.79 µs | 6.13 µs | 1.60 |
| 8192      | 19.96 µs | 14.18 µs | 1.41 | 19.27 µs | 14.50 µs | 1.33 |
| 16384     | 43.46 µs | 31.23 µs | 1.39 | 43.33 µs | 30.24 µs | 1.43 |
| 32768     | 93.06 µs | 67.78 µs | 1.37 | 88.96 µs | 65.35 µs | 1.36 |
| 65536     | 200.95 µs | 143.47 µs | 1.40 | 194.23 µs | 144.32 µs | 1.35 |
| 131072    | 383.05 µs | 303.71 µs | 1.26 | 373.21 µs | 308.40 µs | 1.21 |
| 262144    | 910.34 µs | 681.67 µs | 1.34 | 864.41 µs | 660.74 µs | 1.31 |
| 1048576   | 8.16 ms | 4.41 ms | 1.85 | 8.31 ms | 3.95 ms | 2.11 |

**Reading:** the forward transform of `otfft-rs` takes 1.26 to 2.76 of the time of `realfft`, the inverse
1.21 to 2.64: it is slower at every length, most at the shortest lengths and at 2^20. The complex FFT of length
N/2 is only part of it: the AVX2 `Dif4` of length 32768 takes 115.20 µs in B20 (another run), against 200.95 µs
for the whole real transform of N = 65536 here, so the scalar split and the copy would take about 40% of it.
That is a cross-run estimate, not a measurement of the split. One CPU only.


B28: the real FFT against `realfft`, AVX2 split
-----------------------------------------------
*   **Machine, compiler, crates:** as B27. A single pass, so noise of about 5% applies (B3, B4); the load
    average was 0.6 when it started (0.1 in B27).
*   **Command:** `cargo bench --bench real_fft -- --noplot`, as B27, with the split step of
    `otfft-rs` in AVX2 (`Isa::Avx2`, D42): two bins and their mirrors at once. The `realfft` columns are
    this run's, not B27's. The columns "vs B27" divide the time of `otfft-rs` here by its time there.

| N         | fwd otfft-rs | fwd realfft | otfft-rs / realfft | vs B27 | inv otfft-rs | inv realfft | otfft-rs / realfft | vs B27 |
|----------:|-------------:|------------:|-------------------:|-------:|-------------:|------------:|-------------------:|-------:|
| 16        | 56 ns | 19 ns | 3.01 | 1.08 | 39 ns | 22 ns | 1.80 | 0.74 |
| 32        | 71 ns | 34 ns | 2.08 | 0.92 | 49 ns | 35 ns | 1.42 | 0.60 |
| 64        | 162 ns | 67 ns | 2.42 | 1.02 | 120 ns | 65 ns | 1.83 | 0.68 |
| 256       | 478 ns | 262 ns | 1.82 | 0.87 | 361 ns | 274 ns | 1.32 | 0.64 |
| 1024      | 1.89 µs | 1.30 µs | 1.45 | 0.79 | 1.59 µs | 1.28 µs | 1.24 | 0.70 |
| 2048      | 3.75 µs | 2.87 µs | 1.31 | 0.81 | 3.10 µs | 2.92 µs | 1.06 | 0.67 |
| 4096      | 7.71 µs | 6.27 µs | 1.23 | 0.78 | 7.04 µs | 6.15 µs | 1.15 | 0.72 |
| 8192      | 14.87 µs | 14.09 µs | 1.05 | 0.74 | 12.97 µs | 14.39 µs | 0.90 | 0.67 |
| 16384     | 39.23 µs | 31.82 µs | 1.23 | 0.90 | 33.38 µs | 30.45 µs | 1.10 | 0.77 |
| 32768     | 73.30 µs | 66.62 µs | 1.10 | 0.79 | 68.94 µs | 65.67 µs | 1.05 | 0.77 |
| 65536     | 166.71 µs | 142.14 µs | 1.17 | 0.83 | 149.59 µs | 148.41 µs | 1.01 | 0.77 |
| 131072    | 338.19 µs | 313.06 µs | 1.08 | 0.88 | 305.75 µs | 312.40 µs | 0.98 | 0.82 |
| 262144    | 780.88 µs | 652.54 µs | 1.20 | 0.86 | 729.54 µs | 682.11 µs | 1.07 | 0.84 |
| 1048576   | 8.13 ms | 4.34 ms | 1.87 | 1.00 | 8.30 ms | 3.92 ms | 2.12 | 1.00 |

**Reading:** the forward transform takes 1.05 to 3.01 of the time of `realfft` (B27: 1.26 to 2.76), the inverse 0.90 to 2.12
(B27: 1.21 to 2.64). Compared with B27 the forward transform of `otfft-rs` takes 0.74 to 1.08 of its earlier time, the inverse
0.60 to 1.00. The inverse is faster than `realfft` at N = 8192 (0.90) and level with it at 2^16 to 2^17; the forward transform
is not faster at any length. What is left: at the shortest lengths (N = 16 to 64) it takes 2.1 to 3.0 of the
time of `realfft` forward and 1.4 to 1.8 inverse, and at 2^20 1.9 forward and 2.1 inverse, unchanged by the split
(1.00). Neither was investigated; the copy of the input and the inner complex transform of length N/2 are the
candidates. One CPU only.


B29: threaded two-phase transform against one thread
----------------------------------------------------
*   **Machine, compiler:** as B1 (Ryzen 9 3900X: 12 cores, 24 hardware threads; rustc 1.100.0).
    Two passes, one for 2^19 and 2^21 with the load average at 3.6 when it started, one for the other
    lengths at 0.5, so noise of 5% (B3, B4) and more applies to 2^19 and 2^21.
*   **Command:** `cargo bench --bench threads -- --noplot` (the second pass with the filter
    `"threads/.* threads/(524288|2097152)$"`), median of criterion's estimate, 1 s of measurement per
    entry. In place, forward, no scaling, `ComplexFft::new(n)` (`Dif4` up to 2^19, then `Dif8`, `Avx2`)
    made with `with_threads_from(t, 0)`; the one-thread column is the plain plan. The ratio is the time
    with one thread divided by the time with `t` threads: above 1 the threads win. The scratch buffer
    is allocated outside the timing.

| N     | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|------:|---------:|----------:|----------:|----------:|-----------:|
| 2^12 | 10 µs | 304 µs (0.03x) | 516 µs (0.02x) | 965 µs (0.01x) | 1.29 ms (0.01x) |
| 2^14 | 52 µs | 478 µs (0.11x) | 586 µs (0.09x) | 1.06 ms (0.05x) | 1.50 ms (0.03x) |
| 2^16 | 228 µs | 1.12 ms (0.20x) | 948 µs (0.24x) | 1.26 ms (0.18x) | 1.61 ms (0.14x) |
| 2^17 | 578 µs | 2.15 ms (0.27x) | 1.52 ms (0.38x) | 1.68 ms (0.34x) | 1.99 ms (0.29x) |
| 2^18 | 1.23 ms | 3.92 ms (0.31x) | 2.68 ms (0.46x) | 2.46 ms (0.50x) | 2.71 ms (0.46x) |
| 2^19 | 5.93 ms | 8.21 ms (0.72x) | 5.36 ms (1.11x) | 4.62 ms (1.28x) | 4.50 ms (1.32x) |
| 2^20 | 21.50 ms | 19.02 ms (1.13x) | 13.15 ms (1.64x) | 9.89 ms (2.17x) | 9.01 ms (2.39x) |
| 2^21 | 47.14 ms | 40.69 ms (1.16x) | 30.28 ms (1.56x) | 24.48 ms (1.93x) | 23.64 ms (1.99x) |
| 2^22 | 98.04 ms | 86.67 ms (1.13x) | 62.39 ms (1.57x) | 55.93 ms (1.75x) | 55.36 ms (1.77x) |

*   **Reading:** up to 2^18 the threads lose by factors of 2 to 120: a call costs at least the thread starts
    (about 270 µs with 2 threads and 1.3 ms with 12 here, in 5 phases) and more as the length grows. At 2^19 two threads lose (0.72) and
    four or more win by 1.1 to 1.3. From 2^20 every count wins: 1.13 (2 threads) to 2.39 (12 threads),
    and at 2^22 1.13 to 1.77. `THREADS_MIN_LEN` was 2^20 (D46); B32 supersedes it (D48).
*   **Also:** the one-thread plan takes 21.5 ms at 2^20 against 1.2 ms at 2^18, 17 times more for 4
    times the length: a cache effect. Not investigated here; the two-phase scheme with one thread
    might be faster than the plain plan at these lengths (measured in B31: it is not).


B30: `ffttune`, the fastest class per length (AVX2, one thread)
-----------------------------------------------------------
*   **Machine, compiler:** as B1 (Ryzen 9 3900X, rustc 1.100.0); load average 0.9 when the first run
    started and 1.0 when the second did.
*   **Command:** `cargo run --release --bin ffttune -- --out FILE` (`Isa::Avx2`, lengths 2^1 to 2^22,
    median of 9 batches of about 20 ms; one forward plus one inverse transform, scaled by `1/sqrt N`,
    in microseconds). Run 1 is the table below; run 2 only the last column.
*   **Reading:** the 5% tie mark is the tool's, and a single run has noise of that size (B3, B4). The
    two runs give the same class at 2^6 to 2^15 and 2^18 to 2^22, but differ at 2^3 to 2^5, 2^16 and
    2^17; the tool marks 2^16 and 2^17 as ties in run 2. `Dif4` and `Dit4` are within 12% of each other at
    every length from 2^6 to 2^19. `Dit4` is faster than `Dif4` in run 1 by 6% at 2^7, 8% at 2^9, 11% at
    2^11, 6% at 2^13, 11% at 2^15 and 9% at 2^17, and the second run agrees up to 2^15. From 2^20
    `Dif8` wins (by 9% at 2^20). The default rule (`Kernel::default_for_isa`: `Dif4` up to 2^19,
    `Dif8` above) differs from the fastest class at the odd lengths named; how much a tuned plan
    gains over the default was not measured here, and the default rule is not changed (D47).

| log2 N | Dif4 | Dif8 | Dif16 | Dit4 | Dit8 | Dit16 | fastest, run 1 | fastest, run 2 |
|-------:|-----:|-----:|------:|-----:|-----:|------:|----------------|----------------|
| 6  | 0.232 | 0.378 | 0.563 | 0.245 | 0.321 | 0.337 | Dif4 | Dif4 (tie) |
| 7  | 0.596 | 0.841 | 1.322 | 0.562 | 0.712 | 0.751 | Dit4 | Dit4 (tie) |
| 8  | 0.848 | 1.287 | 2.600 | 0.923 | 1.317 | 1.575 | Dif4 | Dif4 |
| 9  | 2.604 | 3.048 | 5.994 | 2.399 | 2.737 | 3.600 | Dit4 | Dit4 |
| 10 | 4.439 | 7.201 | 10.635 | 4.734 | 5.929 | 6.901 | Dif4 | Dif4 |
| 11 | 12.213 | 13.404 | 25.347 | 10.832 | 13.639 | 30.021 | Dit4 | Dit4 |
| 12 | 20.226 | 34.677 | 59.393 | 20.657 | 56.505 | 88.777 | Dif4 (tie) | Dif4 (tie) |
| 13 | 56.197 | 85.405 | 127 | 52.726 | 85.114 | 121 | Dit4 | Dit4 |
| 14 | 110 | 179 | 247 | 120 | 181 | 255 | Dif4 | Dif4 |
| 15 | 274 | 420 | 565 | 244 | 601 | 754 | Dit4 | Dit4 |
| 16 | 463 | 879 | 1230 | 491 | 1129 | 1823 | Dif4 | Dit4 (tie) |
| 17 | 1319 | 1666 | 2763 | 1201 | 2283 | 3850 | Dit4 | Dif4 (tie) |
| 18 | 2503 | 3853 | 5692 | 2802 | 6512 | 7855 | Dif4 | Dif4 |
| 19 | 12818 | 14618 | 20928 | 13399 | 17346 | 25237 | Dif4 (tie) | Dif4 |
| 20 | 45066 | 41110 | 54945 | 44852 | 45019 | 60496 | Dif8 | Dif8 |
| 21 | 102149 | 90286 | 120638 | 104688 | 93446 | 116717 | Dif8 (tie) | Dif8 (tie) |
| 22 | 210153 | 199441 | 320096 | 214080 | 216703 | 340014 | Dif8 | Dif8 |

Lengths 2^1 to 2^5 (times of 0.04 to 0.4 µs; run 1 marks a tie at 2^2 to 2^5) are not in the table.


B31: the two-phase transform of D46 on one thread, against the plain plan
-------------------------------------------------------------------------
*   **Machine, compiler:** as B1 (Ryzen 9 3900X, rustc 1.100.0); load average about 1 (not recorded).
*   **Command:** a throwaway example (not in the repository): `ComplexFft::new(n)` against the same
    plan with `with_threads_from(1, 0)` and the check of the two-phase code temporarily set to accept one thread
    (`threads >= 1`), `cargo run --release --example`; one forward plus one inverse transform, both
    scaled by `1/sqrt N`, microseconds, median of 9 batches. One pass, so noise of 5% applies.
*   **Question:** B29 showed that the plain plan takes 17 times as long at 2^20 as at 2^18, a cache
    effect; does the two-phase scheme of D46 beat it on one thread (as the C++ `TwoPhase` class does for
    large N)?

| N     | plain | two-phase, 1 thread | two-phase / plain |
|------:|------:|--------------------:|------------------:|
| 2^14  | 103 µs | 250 µs | 2.43 |
| 2^15  | 260 µs | 538 µs | 2.07 |
| 2^16  | 485 µs | 1213 µs | 2.50 |
| 2^17  | 1167 µs | 2614 µs | 2.24 |
| 2^18  | 2381 µs | 5888 µs | 2.47 |
| 2^19  | 11652 µs | 19824 µs | 1.70 |
| 2^20  | 42124 µs | 56337 µs | 1.34 |
| 2^21  | 91984 µs | 125206 µs | 1.36 |
| 2^22  | 196201 µs | 283536 µs | 1.45 |
| 2^23  | 408073 µs | 660842 µs | 1.62 |

*   **Reading:** no. The scheme of D46 (three transposes and a copy, each a full pass over the data) is
    slower than the plain plan at every length, by 1.3x to 2.5x; the gap is smallest at 2^20 to 2^22.
    The plain plan jumps 4.9x from 2^18 to 2^19 (2381 µs to 11652 µs), where the data
    (two buffers of 8 MB) probably no longer fit in this CPU's cache (not checked); the two-phase scheme did not remove that.
    The C++ `TwoPhase` is not this code: it may fuse the transposes with the transforms (not read
    here). Not changed in the library; D46 stays as it is.


B32: the fused two-phase transform on 1 to 12 threads
-----------------------------------------------------
*   **Machine, compiler:** as B1 (Ryzen 9 3900X: 12 cores, 24 hardware threads; rustc 1.100.0); load
    average 0.9 when it started.
*   **Command:** `cargo bench --bench threads -- --noplot`, median of criterion's estimate, 1 s of
    measurement per entry, one pass (noise of 5%, B3, B4). In place, forward, no scaling,
    `ComplexFft::new(n)` (`Dif4` up to 2^19, then `Dif8`; `Avx2`); "plain" is that plan, the others are
    `with_threads_from(t, 0)`: the fused two-phase transform of D48 on `t` threads. The ratio is the
    time of the plain plan divided by the time of the column: above 1 the two-phase transform wins.

| N     | plain | 1 thread | 2 threads | 4 threads | 8 threads | 12 threads |
|------:|------:|---------:|----------:|----------:|----------:|-----------:|
| 2^12 | 11 µs | 30 µs (0.35x) | 119 µs (0.09x) | 198 µs (0.05x) | 362 µs (0.03x) | 357 µs (0.03x) |
| 2^14 | 54 µs | 134 µs (0.40x) | 225 µs (0.24x) | 269 µs (0.20x) | 405 µs (0.13x) | 513 µs (0.10x) |
| 2^16 | 237 µs | 535 µs (0.44x) | 754 µs (0.31x) | 551 µs (0.43x) | 576 µs (0.41x) | 652 µs (0.36x) |
| 2^17 | 567 µs | 1.22 ms (0.47x) | 1.49 ms (0.38x) | 1.06 ms (0.54x) | 828 µs (0.68x) | 882 µs (0.64x) |
| 2^18 | 1.22 ms | 2.76 ms (0.44x) | 2.90 ms (0.42x) | 1.92 ms (0.64x) | 1.31 ms (0.93x) | 1.28 ms (0.96x) |
| 2^19 | 6.00 ms | 7.53 ms (0.80x) | 5.21 ms (1.15x) | 3.75 ms (1.60x) | 2.42 ms (2.48x) | 2.14 ms (2.80x) |
| 2^20 | 21.65 ms | 18.54 ms (1.17x) | 11.20 ms (1.93x) | 7.45 ms (2.91x) | 4.77 ms (4.54x) | 4.12 ms (5.26x) |
| 2^21 | 46.51 ms | 34.84 ms (1.33x) | 27.39 ms (1.70x) | 18.53 ms (2.51x) | 13.41 ms (3.47x) | 10.89 ms (4.27x) |
| 2^22 | 97.88 ms | 76.83 ms (1.27x) | 66.98 ms (1.46x) | 44.28 ms (2.21x) | 32.99 ms (2.97x) | 26.94 ms (3.63x) |

*   **Reading:** up to 2^18 the two-phase transform loses with any number of threads (0.03x to 0.96x:
    the thread starts and, with few threads, the extra pass of the twiddle factors). At 2^19 one
    thread loses (0.80) and two or more win, 1.15x (2) to 2.80x (12). From 2^20 every count wins: 1.17x (1
    thread) to 5.26x (12 threads) at 2^20, and 1.27x to 3.63x at 2^22. B29 (the scheme of D46, 5 passes)
    gave 1.13x to 2.39x at 2^20 and 1.13x to 1.77x at 2^22. One thread: 1.17x, 1.33x and 1.27x at 2^20,
    2^21, 2^22 (the plain plan takes 0.85, 0.75 and 0.79 of the time); at 2^23 the plain plan is faster
    (a throwaway run with the same code, `with_threads_from(1, 0)`: 411 ms for a forward plus an inverse
    transform against 636 ms, one pass; not in the repository).
    Thresholds in the library (D48): two or more threads from 2^19, one thread from 2^20 to 2^22.
*   **Not measured:** other thread counts, other CPUs, and the effect of the physical page layout
    (C++ D53); the C++ library reports that one-thread time at 2^22 depends on it.


B33: the shortest lengths: straight-line transforms against the stages and RustFFT, the real FFT against `realfft`
------------------------------------------------------------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0; `rustfft` 6.4.1, `realfft` 3.5.1);
    load average 0.7 at the start. One pass, 1 s of measurement per entry, so noise of 5% (B3, B4) and
    more at these times (a few ns).
*   **Command:** `cargo bench --bench small -- --noplot`, median of criterion's estimate. In place, forward,
    no scaling, caller-owned scratch. `otfft-rs` is `ComplexFft::new(n)` (`Isa::Avx2`; the straight-line
    transform for 2 to 16, D49), `otfft-rs-stages` is `with_kernel_isa(n, Dif4, Isa::detect())`, the code
    before D49. The real FFT is `RealFft::fwd0` against `realfft`, which writes N/2 + 1 bins where
    `otfft-rs` writes N.

| N  | complex otfft-rs | stages (before) | rustfft | otfft-rs / rustfft |
|---:|-----------------:|----------------:|--------:|-------------------:|
| 2  | 5.3 ns | 19.3 ns | 2.8 ns | 1.89 |
| 4  | 6.0 ns | 22.5 ns | 5.9 ns | 1.02 |
| 8  | 12.4 ns | 28.0 ns | 9.7 ns | 1.28 |
| 16 | 24.5 ns | 32.4 ns | 13.9 ns | 1.76 |
| 32 | 74.9 ns | 75.8 ns | 30.8 ns | 2.43 |
| 64 | 112.3 ns | 115.8 ns | 63.4 ns | 1.77 |

| N   | real otfft-rs | realfft | otfft-rs / realfft |
|----:|--------------:|--------:|-------------------:|
| 4   | 21.8 ns | 7.1 ns | 3.07 |
| 8   | 27.2 ns | 13.3 ns | 2.05 |
| 16  | 44.2 ns | 20.0 ns | 2.21 |
| 32  | 73.8 ns | 35.0 ns | 2.11 |
| 64  | 145.0 ns | 64.6 ns | 2.25 |
| 128 | 213.2 ns | 132.4 ns | 1.61 |

*   **Reading:** the straight-line transforms cut the time of N = 2 to 8 to 0.27, 0.27 and 0.44 of the stages and
    make N = 4 as fast as RustFFT; N = 16 gains 24% and N = 32, 64 are unchanged (no straight-line transform
    there; a version with recursion over arrays for 32 and 64 took 100 and 355 ns, slower than the
    stages, and was dropped). Where the time went (perf, one run each): the n = 4 stage code took 97 cycles per
    call, 46% in the last stage, 11% in `memmove` of the copy-back; the real FFT of N = 8 spent 53% in the scalar split
    (two calls for three bins). The scalar split for N <= 32 as one loop took the real FFT of N = 4 to 16 from
    27.8, 33.2 and 55.5 ns to 20.9, 26.7 and 43.5 ns (an earlier pass of this benchmark); at N = 64 the loop was slower than the
    AVX2 pairs (165 against 144 ns), so the limit is 32. A `% m` in the scalar split (an integer division per
    call) was removed. The real FFT is still 1.6x to 3.1x the time of `realfft` at these lengths: the fixed cost of
    `process_fwd` (checks, the copy into pairs, three function calls) is about 15 ns, and the stage
    code of N = 32 and 64 is slow (odd log2 N has a scalar radix-2 stage). Not investigated further.


B34: the real FFT at 2^21 to 2^23 with the one-thread two-phase transform inside
--------------------------------------------------------------------------------
*   **Machine, compiler, crates:** as B27 (Ryzen 9 3900X, rustc 1.100.0; `realfft` 3.5.1); load average 0.2
    when it started. One pass per column pair, noise of 5% (B3, B4).
*   **Command:** `cargo bench --bench real_fft -- --noplot "/(2097152|4194304|8388608)$"` on `main` (before)
    and on the branch where `ComplexFft::new` calls `with_threads(1)` (after, D50); out of place, no scaling,
    as B27. The inner complex transform has N/2 = 2^20 to 2^22 values, inside the range of `SERIAL_TWO_PHASE_LEN`.
    "after / before" divides the time of `otfft-rs` after by before; "/ realfft" divides it by the time of `realfft` of that run.

| N | fwd before | fwd after | after / before | fwd realfft | after / realfft | inv before | inv after | after / before | inv realfft | after / realfft |
|--:|-----------:|----------:|---------------:|------------:|----------------:|-----------:|----------:|---------------:|------------:|----------------:|
| 2^21 | 26.1 ms | 20.8 ms | 0.80 | 10.1 ms | 2.06 | 25.0 ms | 20.0 ms | 0.80 | 10.0 ms | 2.00 |
| 2^22 | 56.5 ms | 43.5 ms | 0.77 | 23.5 ms | 1.85 | 54.0 ms | 45.3 ms | 0.84 | 23.2 ms | 1.95 |
| 2^23 | 118.2 ms | 99.7 ms | 0.84 | 57.2 ms | 1.74 | 146.1 ms | 101.2 ms | 0.69 | 57.8 ms | 1.75 |

*   **Reading:** the real FFT takes 0.77 to 0.84 of its time forward and 0.69 to 0.84 inverse, in line with the
    complex transform (B32: 0.75 to 0.85). It is still 1.7x to 2.1x the time of `realfft` at these lengths, so the
    gap of B28 at 2^20 (1.9x, 2.1x) is not a cache effect of the complex transform alone: the split (two passes over the
    whole spectrum, one thread) and the copy of the input are the candidates, as in B28.


B35: lengths that are not a power of two, against RustFFT
---------------------------------------------------------
*   **Machine, compiler, crates:** as B1 (Ryzen 9 3900X, rustc 1.100.0; `rustfft` 6.4.1); load average 0.3 when it
    started. One pass, 1 s of measurement per entry, noise of 5% (B3, B4).
*   **Command:** `cargo bench --bench other_lengths -- --noplot`, median of criterion's estimate. In place, forward,
    no scaling, caller-owned scratch (`scratch_len()` for `otfft-rs`; Bluestein needs twice the padded length).
    `otfft-rs` is `ComplexFft::new(n)`: mixed radix (D44, scalar generic stages, `Isa::Scalar`) for the first table,
    Bluestein (D45, power-of-two padding with the AVX2 transform inside) for the second. RustFFT plans each length
    itself (its planner picks butterflies, mixed radix, Rader or Bluestein).

Mixed radix (prime factors 2, 3, 5, 7 only):

| N | otfft-rs | rustfft | otfft-rs / rustfft |
|---:|---:|---:|---:|
| 12 | 176 ns | 16 ns | 10.99 |
| 60 | 1.4 µs | 89 ns | 15.25 |
| 360 | 10.4 µs | 724 ns | 14.43 |
| 1000 | 41.0 µs | 2.7 µs | 15.27 |
| 5040 | 240.9 µs | 15.5 µs | 15.55 |
| 10080 | 512.6 µs | 33.8 µs | 15.15 |
| 59049 | 2.6 ms | 271.3 µs | 9.72 |
| 100000 | 6.6 ms | 475.4 µs | 13.85 |
| 1000000 | 85.1 ms | 10.4 ms | 8.23 |

Bluestein (a prime factor above 7):

| N | otfft-rs | rustfft | otfft-rs / rustfft |
|---:|---:|---:|---:|
| 11 | 222 ns | 15 ns | 15.06 |
| 13 | 224 ns | 29 ns | 7.86 |
| 22 | 358 ns | 45 ns | 8.02 |
| 101 | 1.3 µs | 826 ns | 1.52 |
| 1009 | 13.7 µs | 7.7 µs | 1.77 |
| 4001 | 60.0 µs | 36.0 µs | 1.67 |
| 10007 | 273.8 µs | 159.4 µs | 1.72 |
| 46189 | 1.3 ms | 745.4 µs | 1.73 |
| 100003 | 2.9 ms | 2.4 ms | 1.22 |
| 1000003 | 83.4 ms | 54.8 ms | 1.52 |

*   **Reading:** mixed radix takes 8x to 16x the time of RustFFT at every length measured (11x at 12, 14x to 16x at 60 to 10,080,
    8x at 10^6). The stages are generic and scalar, `r^2` multiplications per butterfly (D44), so this is expected; no
    SIMD and no radix-specific butterfly. Bluestein takes 1.2x to 1.8x the time of RustFFT from N = 101 up, and 8x to 15x
    for the shortest primes 11 and 13 and for 22, where the padded length (32 or 64) and three transforms of it
    cost far more than a direct small-prime butterfly. The prime 1,000,003 takes 83 ms against 55 ms.
*   **Not measured:** other CPUs; the break-even between Bluestein and a direct radix for a prime factor of 11 to 100 (D13,
    D45: no direct radix exists here); the padding to a smooth length instead of a power of two (the padded length of
    11 is 32, of 100,003 is 262,144); forward only.


B36: mixed radix with radix-specific butterflies
------------------------------------------------
*   **Machine, compiler, crates:** as B35 (Ryzen 9 3900X, rustc 1.100.0; `rustfft` 6.4.1); load average 0.1 when
    it started. One pass, noise of 5% (B3, B4).
*   **Command:** `cargo bench --bench other_lengths -- --noplot mixed_radix`, as B35. "Before" is B35 (generic stage,
    `r^2` complex multiplications per butterfly, twiddle factor read for every value); "after" has the butterflies of D52
    for the radices 2, 3, 4, 5 and 7 and reads the twiddle factors once per `p`. "RustFFT" is this run's.

| N | before (B35) | after | after / before | rustfft | after / rustfft |
|--:|-------------:|------:|---------------:|--------:|----------------:|
| 12 | 176 ns | 84 ns | 0.48 | 16 ns | 5.33 |
| 60 | 1.4 µs | 375 ns | 0.28 | 92 ns | 4.09 |
| 360 | 10.4 µs | 2.3 µs | 0.22 | 722 ns | 3.21 |
| 1000 | 41.0 µs | 6.9 µs | 0.17 | 2.7 µs | 2.58 |
| 5040 | 240.9 µs | 42.2 µs | 0.18 | 15.8 µs | 2.67 |
| 10080 | 512.6 µs | 92.3 µs | 0.18 | 32.8 µs | 2.81 |
| 59049 | 2.64 ms | 678.8 µs | 0.26 | 268.3 µs | 2.53 |
| 100000 | 6.59 ms | 1.07 ms | 0.16 | 465.2 µs | 2.30 |
| 1000000 | 85.14 ms | 21.16 ms | 0.25 | 10.21 ms | 2.07 |

*   **Reading:** the mixed-radix transform takes 0.16 to 0.48 of its earlier time (0.16 to 0.28 from N = 60), and is
    2.1x to 5.3x the time of RustFFT instead of 8x to 16x (5.3x at 12, 2.1x at 10^6). Still scalar code with one
    complex value at a time; the C++ library has AVX passes for the radices 3, 5 and 7 (its D28, D64; not read here).
    One CPU; forward only.


B37: the real FFT at even lengths that are not a power of two, against `realfft`
--------------------------------------------------------------------------------
*   **Machine, compiler, crates:** as B35 (Ryzen 9 3900X, rustc 1.100.0; `realfft` 3.5.1); load average 1.1 when it
    started (above the 0.1 to 0.5 of the other runs). One pass, noise of 5% (B3, B4) and more.
*   **Command:** `cargo bench --bench other_lengths -- --noplot real_other`; `RealFft::fwd0` against `realfft`'s forward
    plan with a scratch buffer, out of place, no scaling. `otfft-rs` writes all N bins, `realfft` N/2 + 1. The half
    transform is mixed radix for 24 (12), 120 (60), 1000 (500), 10,080 (5,040) and 100,000 (50,000) and Bluestein for
    20,014 (10,007) and 200,006 (100,003); the Bluestein plan needs a scratch buffer larger than N/2, which `RealFft`
    allocates on each call (D53).

| N | otfft-rs | realfft | otfft-rs / realfft |
|--:|---------:|--------:|-------------------:|
| 24 | 146 ns | 29 ns | 5.00 |
| 120 | 573 ns | 156 ns | 3.67 |
| 1000 | 4.3 µs | 2.1 µs | 2.06 |
| 10080 | 54.1 µs | 20.8 µs | 2.60 |
| 20014 | 294.6 µs | 169.2 µs | 1.74 |
| 100000 | 665.0 µs | 276.7 µs | 2.40 |
| 200006 | 3.80 ms | 2.62 ms | 1.45 |

*   **Reading:** 1.5x to 5.0x the time of `realfft`: 5.0x at 24, 3.7x at 120, 2.1x to 2.6x from 1000 to 10^5, 1.5x to 1.7x
    for the Bluestein halves (a call allocates the scratch buffer). In line with the complex transforms of B35 and B36
    (mixed radix 2.1x to 5.3x RustFFT), plus the split and the copy of the input. One CPU; forward only.


B38: mixed radix with AVX2 stages
---------------------------------
*   **Machine, compiler, crates:** as B35 (Ryzen 9 3900X, rustc 1.100.0; `rustfft` 6.4.1). One pass, noise of 5% (B3, B4).
*   **Command:** `cargo bench --bench other_lengths -- --noplot mixed_radix`, as B35. "Before" is B36 (scalar butterflies);
    "after" is D54 (AVX2 stages for `s >= 2`). "RustFFT" is this run's.

| N | before | after | after / before | RustFFT | after / RustFFT |
|--:|-------:|------:|---------------:|--------:|----------------:|
| 12 | 84 ns | 71.5 ns | 0.85 | 15.9 ns | 4.5 |
| 60 | 375 ns | 254 ns | 0.68 | 90.8 ns | 2.8 |
| 360 | 2.32 µs | 1.50 µs | 0.65 | 729 ns | 2.1 |
| 1000 | 6.94 µs | 4.44 µs | 0.64 | 2.67 µs | 1.7 |
| 5040 | 42.2 µs | 25.1 µs | 0.59 | 15.9 µs | 1.6 |
| 10080 | 92.3 µs | 56.2 µs | 0.61 | 34.1 µs | 1.7 |
| 59049 | 679 µs | 368 µs | 0.54 | 274 µs | 1.3 |
| 100000 | 1.07 ms | 636 µs | 0.59 | 471 µs | 1.4 |
| 1000000 | 21.2 ms | 19.6 ms | 0.92 | 10.3 ms | 1.9 |

*   **Reading:** 0.54 to 0.85 of the earlier time up to 10^5, 0.92 at 10^6 (memory bound, and the stage with `s = 1`
    stays scalar); 1.3x to 4.5x the time of RustFFT instead of 2.1x to 5.3x. The real FFT with a mixed half
    (`real_other`, same run, not compared before/after in a quiet pass) took 125 ns at N = 24 and 358 ns at N = 120
    (B37: 146 ns, 573 ns). One CPU; forward only.


B39: mixed radix with the first stage in AVX2
---------------------------------------------
*   **Machine, compiler, crates:** as B38. One pass, noise of 5%. "RustFFT" is the column of B38 (same machine, earlier run).
*   **Command:** `cargo bench --bench other_lengths -- --noplot mixed_radix`. "Before" is B38, "after" has D55.

| N | before | after | after / before | after / RustFFT |
|--:|-------:|------:|---------------:|----------------:|
| 12 | 71.5 ns | 48.4 ns | 0.68 | 3.0 |
| 60 | 254 ns | 193 ns | 0.76 | 2.1 |
| 360 | 1.50 µs | 1.03 µs | 0.69 | 1.4 |
| 1000 | 4.44 µs | 3.29 µs | 0.74 | 1.2 |
| 5040 | 25.1 µs | 18.2 µs | 0.73 | 1.1 |
| 10080 | 56.2 µs | 42.2 µs | 0.75 | 1.2 |
| 59049 | 368 µs | 306 µs | 0.83 | 1.1 |
| 100000 | 636 µs | 503 µs | 0.79 | 1.1 |
| 1000000 | 19.6 ms | 19.4 ms | 0.99 | 1.9 |

*   **Reading:** 0.68 to 0.83 of the earlier time up to 10^5, none at 10^6 (memory bound); 1.1x to 3.0x the time of
    RustFFT (RustFFT's times from B38, not re-run). One CPU; forward only.


B40: the real FFT without the copy pass
---------------------------------------
*   **Machine, compiler, crates:** as B35 (Ryzen 9 3900X, rustc 1.100.0; `realfft` 3.5.1). One pass.
*   **Command:** `cargo bench --bench real_fft -- --noplot real_fwd` (otfft-rs against `realfft`, criterion), and for
    before/after a harness outside the repository (best of 7 batches, `fwd0`, with and without the change of D56, same
    session, same inputs).

| N | before | after | after / before | realfft | otfft-rs / realfft (criterion) |
|--:|-------:|------:|---------------:|--------:|-------------------------------:|
| 2^6 | 0.17 µs | 0.15 µs | 0.88 | 64 ns | 2.5 |
| 2^8 | 0.48 µs | 0.44 µs | 0.92 | 268 ns | 1.6 |
| 2^10 | 1.89 µs | 1.74 µs | 0.92 | 1.29 µs | 1.4 |
| 2^12 | 7.92 µs | 7.32 µs | 0.92 | 6.4 µs | 1.15 |
| 2^14 | 36.9 µs | 34.5 µs | 0.93 | 31.1 µs | 1.14 |
| 2^16 | 157 µs | 147 µs | 0.94 | 142 µs | 1.08 |
| 2^18 | 742 µs | 685 µs | 0.92 | 640 µs | 1.12 |
| 2^20 | 8.11 ms | 7.32 ms | 0.90 | 4.27 ms | 1.68 |
| 2^21 | 20.2 ms | 18.4 ms | 0.91 | 10.3 ms | 1.93 |
| 2^22 | 41.9 ms | 37.8 ms | 0.90 | 23.0 ms | 1.73 |

*   **Reading:** 0.88 to 0.94 of the earlier time. Up to 2^18 the forward real FFT is 1.1x to 1.2x `realfft` (it was 1.2x to
    1.3x); from 2^20 it is 1.7x to 1.9x, and there the half transform (2^19 and above) is most of the time: the plain
    complex plan takes 5.7 ms at 2^19 against 1.1 ms at 2^18 (B31: 4.9x for twice the length) and the one-thread two-phase plan
    7.1 ms at 2^19 (0.81x of plain), so the next step is the cache behaviour of the complex transform, not the real split.
    The ratio column is a different pass from the before/after columns (criterion, not best-of). Inverse not measured.


B41: the one-thread two-phase transform at 2^19
-----------------------------------------------
*   **Machine, compiler, crates:** as B35 (Ryzen 9 3900X, rustc 1.100.0; `rustfft` 6.4.1). Best of 5 to 7 batches in a harness
    outside the repository (in place, forward, no scaling, `ComplexFft::new`), one pass: noise of 5%.
*   **Shapes, 2^19 on one thread** (`M` = 2^a, `C`): (9, 8) 4.94 to 5.23 ms in three passes, (8, 8) 4.94 to 5.06, (10, 8) 5.0 to 5.1,
    (9, 16) 5.05 to 5.2, (10, 4) 6.6 (the old shape), plain plan 5.8 to 5.9 ms. At 2^20 to 2^22 the grid gave (9, 8) 15.1,
    (10, 8) 16.3, (10, 16) 16.0 ms at 2^20 and no clear winner over the table at the other two lengths.
*   **Before / after:** the complex transform of 2^19 takes 5.85 ms plain and 5.00 ms two-phase (1.17x); the forward real FFT of
    2^20 takes 7.4 ms before and 7.2 ms after (0.97). RustFFT, same harness: 2^18 1.19 ms, 2^19 3.65 ms, 2^20 9.85 ms (otfft-rs
    1.15, 5.89, 15.3 ms before).
*   **Reading:** a small gain at 2^19. The plain plan takes 5.1x for twice the length from 2^18 to 2^19 and RustFFT 3.1x; the
    two-phase plan does not remove the jump (D57). The real FFT of 2^20 gains little because the split and the 16 MB output
    stay (about 1.7 ms of the 7.2). One CPU.


B42: against the C++ library, resident input, complex and real, 2^1 to 2^23, smooth and prime lengths
-----------------------------------------------------------------------------------------------
*   **Machine, compiler:** Ryzen 9 3900X, Linux, one thread, load average about 1.2, 2026-12-15; rustc 1.100.0, `otfft-rs` at
    d299355 (after PR 57); DEWETRON/otfft `master` a5c21c2 built with g++ 15.2.0, Release, `OTFFT` in its output (its own
    choice of backend and algorithm), built from a `git archive` of `origin/master` in a scratch directory.
*   **Commands (C++):** `cmake -S . -B build -DCMAKE_BUILD_TYPE=Release -DOTFFT_BUILD_BENCHMARKS=ON`, then
    `otfft_bench --lib OTFFT --threads 1 --input resident --kinds complex,real --sizes pow2all,smooth,prime --max-n 8388608
    --samples 7`. **Rust:** a harness outside the repository that copies the method of `bench.cpp` (resident mode: the input
    is refilled every 64 runs, never in between; median of 7 samples of at least 2 ms; forward, no scale): `ComplexFft::new(n)`
    with `process(..., Scale::None)` in place, and `RealFft::new(n)` with `fwd0`. It agrees with criterion where both were run
    (4096: 10.1 µs, 65536: 224 µs in criterion against 10.09 µs and 220 µs). Each program ran twice, one after the other, and the
    table has the faster of the two runs; the runs differed by 1% to 5% at most lengths and more at a few (1024 complex: 17%, 16384
    real: 3.6x in one program, 4096 real: 2x), so ratios within 10% mean little.
*   **What differs:** `RealFft::fwd0` writes all N bins, the C++ library N/2 + 1 (so the Rust program writes about twice the
    bytes); C++ buffers are aligned to 64 bytes, ours come from `Vec`; `RealFft` and the C++ real transform need an even N, so the
    prime lengths have no real column; the C++ column for 2^24 and above was not run (`--max-n 8388608`), nor were the DCT, the
    round trip, more than one thread and the fresh mode.

| N | complex otfft-rs | complex C++ | ratio | real otfft-rs | real C++ | ratio |
|--:|--:|--:|--:|--:|--:|--:|
| 2^1 | 5.8 ns | 6.6 ns | 0.88 | 20.4 ns | 7.0 ns | 2.91 |
| 2^2 | 6.4 ns | 7.3 ns | 0.88 | 23.4 ns | 14.0 ns | 1.67 |
| 2^3 | 13.3 ns | 10.4 ns | 1.28 | 29.1 ns | 15.9 ns | 1.83 |
| 2^4 | 33.1 ns | 13.7 ns | 2.42 | 45.0 ns | 20.9 ns | 2.15 |
| 2^5 | 92.4 ns | 27.9 ns | 3.31 | 72.8 ns | 28.1 ns | 2.59 |
| 2^6 | 131.2 ns | 54.0 ns | 2.43 | 148.7 ns | 61.4 ns | 2.42 |
| 2^7 | 269.1 ns | 121.1 ns | 2.22 | 223.0 ns | 94.2 ns | 2.37 |
| 2^8 | 430.5 ns | 299.6 ns | 1.44 | 431.4 ns | 197.3 ns | 2.19 |
| 2^9 | 1.13 µs | 645.1 ns | 1.75 | 748.3 ns | 454.7 ns | 1.65 |
| 2^10 | 2.35 µs | 1.59 µs | 1.48 | 1.74 µs | 946.2 ns | 1.84 |
| 2^11 | 5.43 µs | 3.52 µs | 1.55 | 3.25 µs | 2.23 µs | 1.46 |
| 2^12 | 10.09 µs | 8.59 µs | 1.17 | 7.23 µs | 4.88 µs | 1.48 |
| 2^13 | 24.84 µs | 17.10 µs | 1.45 | 14.29 µs | 13.21 µs | 1.08 |
| 2^14 | 50.02 µs | 37.87 µs | 1.32 | 34.52 µs | 25.19 µs | 1.37 |
| 2^15 | 110.42 µs | 81.00 µs | 1.36 | 68.90 µs | 58.45 µs | 1.18 |
| 2^16 | 220.58 µs | 188.41 µs | 1.17 | 147.20 µs | 118.64 µs | 1.24 |
| 2^17 | 535.24 µs | 495.45 µs | 1.08 | 293.68 µs | 261.10 µs | 1.12 |
| 2^18 | 1.12 ms | 1.54 ms | 0.73 | 689.29 µs | 641.53 µs | 1.07 |
| 2^19 | 5.05 ms | 4.41 ms | 1.15 | 1.64 ms | 1.97 ms | 0.83 |
| 2^20 | 14.82 ms | 9.80 ms | 1.51 | 6.87 ms | 5.15 ms | 1.33 |
| 2^21 | 32.03 ms | 20.36 ms | 1.57 | 18.97 ms | 12.34 ms | 1.54 |
| 2^22 | 72.24 ms | 63.57 ms | 1.14 | 43.24 ms | 25.95 ms | 1.67 |
| 2^23 | 198.07 ms | 103.93 ms | 1.91 | 94.77 ms | 75.63 ms | 1.25 |
| 480 | 1.38 µs | 722.3 ns | 1.91 | 881.9 ns | 530.0 ns | 1.66 |
| 1000 | 3.38 µs | 1.82 µs | 1.85 | 2.01 µs | 1.14 µs | 1.77 |
| 3000 | 11.29 µs | 6.49 µs | 1.74 | 6.97 µs | 4.00 µs | 1.74 |
| 10080 | 41.70 µs | 25.00 µs | 1.67 | 23.62 µs | 14.71 µs | 1.61 |
| 100000 | 524.67 µs | 306.62 µs | 1.71 | 298.59 µs | 205.51 µs | 1.45 |
| 1000000 | 19.26 ms | 10.78 ms | 1.79 | 6.56 ms | 5.10 ms | 1.29 |
| 1009 | 13.02 µs | 10.25 µs | 1.27 | - | - | - |
| 10007 | 259.60 µs | 139.29 µs | 1.86 | - | - | - |
| 100003 | 3.04 ms | 1.97 ms | 1.54 | - | - | - |

*   **Reading (complex):** from 2^8 to 2^18 `otfft-rs` takes 0.73x to 1.75x the C++ time (1.1x to 1.5x for most of them; 0.73x at
    2^18, where its plain plan is faster, 1.17x at 2^12 and 2^16). At 2^1 and 2^2 it is faster (0.88x), 1.3x at 8, and 2.2x to 3.3x
    at 16 to 128 (3.3x at 32, 2.4x at 64: the open item "complex 32/64", the scalar radix-2 stage at odd exponents). From 2^19 it
    takes 1.1x to 1.9x (1.15x at 2^19, 1.5x to 1.6x at 2^20 and 2^21, 1.14x at 2^22, 1.9x at 2^23, where `ComplexFft::new` has no
    two-phase plan on one thread). Mixed radix 1.7x to 1.9x, primes (Bluestein) 1.3x to 1.9x.
*   **Reading (real):** 0.83x to 2.9x. 1.1x to 1.5x from 2^11 to 2^19 (0.83x at 2^19), 1.3x to 1.7x from 2^20 to 2^23, 1.7x to 2.6x
    for 2^3 to 2^8 (the fixed cost of a call, B33), 2.9x at N = 2. Smooth lengths 1.3x to 1.8x.
*   **Not claimed:** why the C++ library is faster at a length: its code was not read for this, nor profiled; the numbers of B15
    (fresh mode, an earlier state of this library) are not repeated here. One CPU; one machine; two runs.


B43: complex 16 and 32 with the register transform, against the C++ library and RustFFT
--------------------------------------------------------------------------------------
*   **Machine, compiler, programs:** as B42 (Ryzen 9 3900X, one thread, rustc 1.100.0, DEWETRON/otfft a5c21c2 built with g++ 15.2.0,
    RustFFT 6.4.1), 2026-12-15, load average about 1.
*   **Command:** C++: `otfft_bench --lib OTFFT --threads 1 --input resident --kinds complex --sizes pow2all --max-n 256
    --samples 7`; Rust: a harness outside the repository with the method of B42 (resident, refill every 64 runs, median of 7
    samples of 2 ms, forward, no scale, in place), for `ComplexFft::new` and RustFFT's `process_with_scratch`. One pass.

| N | before (B42) | after | C++ | RustFFT | after / C++ |
|--:|-------------:|------:|----:|--------:|------------:|
| 2 | 5.8 ns | 5.8 ns | 6.9 ns | 3.0 ns | 0.84 |
| 4 | 6.4 ns | 6.6 ns | 7.6 ns | 6.1 ns | 0.87 |
| 8 | 13.3 ns | 13.6 ns | 10.6 ns | 9.6 ns | 1.28 |
| 16 | 33.1 ns | 13.7 ns | 14.2 ns | 13.8 ns | 0.96 |
| 32 | 92.4 ns | 30.6 ns | 29.2 ns | 27.1 ns | 1.05 |
| 64 | 131 ns | 107 ns | 56.3 ns | 61.9 ns | 1.90 |
| 128 | 269 ns | 242 ns | 125.6 ns | 129.6 ns | 1.92 |
| 256 | 431 ns | 391 ns | 304.5 ns | 294.7 ns | 1.29 |

*   **Reading:** 16 and 32 are at the C++ and RustFFT times (0.96x and 1.05x of the C++ time; they were 2.4x and 3.3x in B42).
    "Before" is B42's run, in which 16 took 33 ns (23.5 ns in a quieter run of another harness that ran at the same time
    as the development), so part of the gain at 16 is noise of the first harness; the gain at 32 is 3x. 64 and 128 are
    unchanged by this step (the differences are noise of the two runs) and stay at 1.9x the C++ time.
*   **How the development went (perf, N = 64, instructions per call):** the stages take about 1900 instructions and 560 cycles
    (the first stage 37%); the register version with loops took 1260 (17% in `memset` of the zeroed arrays), 1180 with
    macro-unrolled loops but 600 cycles because of 440 vector moves through the stack; so the same design is only good
    while the live vectors fit the 16 registers (N = 16, 32).


B44: four-way comparison: otfft-rs, the C++ library, RustFFT and FFTW (through its Rust binding)
------------------------------------------------------------------------------------------------
*   **Machine, compiler, programs:** as B42 (Ryzen 9 3900X, Linux, one thread, load average 0.4 to 0.6 at the start; rustc 1.100.0,
    `otfft-rs` at the merge of PR 59; DEWETRON/otfft `master` a5c21c2 with g++ 15.2.0; RustFFT 6.4.1, `realfft` 3.5.1; FFTW 3.3.10, the
    Debian package, `libfftw3.so.3`, the library that the C++ benchmark links too).
*   **Method (the same for every library, copied from `benchmarks/bench.cpp`):** one forward, unnormalised transform, plan built before,
    "resident" input: it is not written between runs, but a transform in place destroys its input, which is refilled every 64 runs;
    the median of 7 samples of at least 2 ms. `otfft-rs` and RustFFT in place; FFTW out of place with `FFTW_MEASURE` and no planning
    limit, as in the C++ program. Real: `RealFft::fwd0` (all N bins), `realfft` and FFTW `r2c` (N / 2 + 1 bins), the C++ real
    transform (N / 2 + 1 bins). Every result is checked against RustFFT (complex) or FFTW (real) at a relative error below 1e-9
    before it is timed.
*   **Commands:** `cargo bench --features fftw --bench four_way -- --sizes pow2,smooth,prime` (new, `benches/four_way.rs`, with a
    real-to-complex plan added to `benches/support/fftw.rs`); C++: `otfft_bench --lib OTFFT --threads 1 --input resident --kinds
    complex,real --sizes pow2all,smooth,prime --max-n 4194304 --samples 7`, and the same with `--lib FFTW` for the cross-check below.
    Both programs ran twice, one after the other, and the table has the faster of the two runs for each entry.
*   **Cross-check of the two harnesses:** FFTW through the Rust binding takes 0.88x to 1.05x of FFTW in the C++ program for N from 16
    (complex and real, powers of two and smooth lengths), and 0.72x to 0.97x for N from 2 to 8 (the Rust harness has less overhead
    per call there). For the prime lengths it is 1.01x (1009), 0.52x (10007) and 0.65x (100003): FFTW plans a prime length
    differently from one run to the next of `FFTW_MEASURE` (the C++ program forgets its wisdom before each plan, the Rust binding
    does not), so the FFTW prime entries say little. The harness is therefore about as fast as the C++ one; ratios within 5% are noise.
*   **What differs:** buffers: C++ ones are aligned to 64 bytes, ours come from `Vec` (and `fftw_malloc` for FFTW); the real
    `otfft-rs` writes N bins, the others N / 2 + 1; one machine, one CPU; 2^23 and above, the DCT, threads and the inverse were not run.

**Complex** (time per transform; the fastest of the four in bold; ratio = otfft-rs / fastest)

| N | otfft-rs | C++ otfft | RustFFT | FFTW | ratio |
|--:|--:|--:|--:|--:|--:|
| 2 | 7.1 ns | 6.8 ns | **3.0 ns** | 5.1 ns | 2.37 |
| 4 | 7.0 ns | 7.6 ns | **5.8 ns** | 5.9 ns | 1.21 |
| 8 | 13.0 ns | 10.6 ns | 9.2 ns | **8.5 ns** | 1.53 |
| 16 | 13.4 ns | 14.0 ns | **13.3 ns** | 15.9 ns | 1.01 |
| 32 | 36.4 ns | 28.8 ns | **25.1 ns** | 32.1 ns | 1.45 |
| 64 | 100.4 ns | **55.2 ns** | 59.1 ns | 59.7 ns | 1.82 |
| 128 | 229.6 ns | 123.7 ns | 123.2 ns | **120.9 ns** | 1.90 |
| 256 | 393.7 ns | 305.4 ns | 280.7 ns | **263.1 ns** | 1.50 |
| 480 | 1.34 µs | **734.7 ns** | 1.02 µs | 751.9 ns | 1.83 |
| 512 | 1.03 µs | 654.4 ns | 734.2 ns | **601.1 ns** | 1.71 |
| 1000 | 3.42 µs | **1.85 µs** | 2.67 µs | 1.92 µs | 1.85 |
| 1009 | 12.82 µs | 10.34 µs | **7.73 µs** | 18.60 µs | 1.66 |
| 1024 | 2.21 µs | 1.65 µs | 1.79 µs | **1.37 µs** | 1.61 |
| 2048 | 5.18 µs | 3.59 µs | 4.05 µs | **3.51 µs** | 1.47 |
| 3000 | 11.12 µs | 6.62 µs | 9.03 µs | **6.52 µs** | 1.70 |
| 4096 | 9.41 µs | **8.73 µs** | 9.58 µs | 8.81 µs | 1.08 |
| 8192 | 24.03 µs | **17.65 µs** | 21.27 µs | 19.43 µs | 1.36 |
| 10007 | 243.36 µs | **134.89 µs** | 155.20 µs | 178.87 µs | 1.80 |
| 10080 | 42.87 µs | **24.82 µs** | 34.53 µs | 28.43 µs | 1.73 |
| 16384 | 49.69 µs | **39.33 µs** | 48.14 µs | 49.28 µs | 1.26 |
| 32768 | 109.15 µs | **84.31 µs** | 104.02 µs | 113.26 µs | 1.29 |
| 65536 | 218.62 µs | **193.71 µs** | 226.47 µs | 251.98 µs | 1.13 |
| 100000 | 503.99 µs | **318.46 µs** | 469.50 µs | 371.30 µs | 1.58 |
| 100003 | 2.91 ms | **1.82 ms** | 2.42 ms | 2.61 ms | 1.60 |
| 131072 | 556.77 µs | 507.32 µs | **488.14 µs** | 553.30 µs | 1.14 |
| 262144 | 1.21 ms | 1.59 ms | **1.16 ms** | 1.27 ms | 1.04 |
| 524288 | 5.12 ms | 4.52 ms | **3.53 ms** | 4.95 ms | 1.45 |
| 1000000 | 19.26 ms | **10.01 ms** | 10.02 ms | 10.39 ms | 1.92 |
| 1048576 | 14.90 ms | 10.06 ms | **9.37 ms** | 12.01 ms | 1.59 |
| 2097152 | 31.88 ms | **20.80 ms** | 21.06 ms | 25.72 ms | 1.53 |
| 4194304 | 78.89 ms | **43.44 ms** | 47.60 ms | 52.49 ms | 1.82 |

**Real** (time per transform; the fastest of the four in bold; ratio = otfft-rs / fastest)

| N | otfft-rs | C++ otfft | realfft | FFTW | ratio |
|--:|--:|--:|--:|--:|--:|
| 2 | 20.4 ns | **7.1 ns** | 9.4 ns | 7.4 ns | 2.87 |
| 4 | 23.2 ns | 14.3 ns | **6.7 ns** | 8.1 ns | 3.46 |
| 8 | 28.6 ns | 16.1 ns | 12.4 ns | **10.2 ns** | 2.80 |
| 16 | 45.1 ns | 21.0 ns | **17.9 ns** | **17.9 ns** | 2.52 |
| 32 | 75.2 ns | **29.1 ns** | 33.4 ns | 36.5 ns | 2.58 |
| 64 | 91.1 ns | **62.6 ns** | 65.2 ns | 66.4 ns | 1.46 |
| 128 | 187.1 ns | **94.7 ns** | 130.2 ns | 118.7 ns | 1.98 |
| 256 | 398.2 ns | **198.3 ns** | 257.2 ns | 232.5 ns | 2.01 |
| 480 | 916.5 ns | 523.5 ns | 767.3 ns | **458.3 ns** | 2.00 |
| 512 | 685.0 ns | **461.5 ns** | 560.1 ns | 465.1 ns | 1.48 |
| 1000 | 2.11 µs | **1.13 µs** | 2.15 µs | 1.27 µs | 1.87 |
| 1024 | 1.63 µs | **959.7 ns** | 1.28 µs | 974.8 ns | 1.70 |
| 2048 | 3.13 µs | 2.21 µs | 2.90 µs | **2.15 µs** | 1.45 |
| 3000 | 7.26 µs | **4.00 µs** | 6.01 µs | 4.16 µs | 1.81 |
| 4096 | 6.95 µs | **4.77 µs** | 6.40 µs | 5.02 µs | 1.46 |
| 8192 | 13.04 µs | 13.06 µs | 14.03 µs | **11.26 µs** | 1.16 |
| 10080 | 24.14 µs | **14.68 µs** | 21.64 µs | 16.11 µs | 1.64 |
| 16384 | 31.56 µs | 25.40 µs | 30.34 µs | **24.47 µs** | 1.29 |
| 32768 | 64.77 µs | **58.60 µs** | 65.47 µs | 60.51 µs | 1.11 |
| 65536 | 138.03 µs | 170.36 µs | 145.81 µs | **132.41 µs** | 1.04 |
| 100000 | 308.68 µs | **203.63 µs** | 286.10 µs | 209.70 µs | 1.52 |
| 131072 | 278.00 µs | **262.91 µs** | 309.22 µs | 291.28 µs | 1.06 |
| 262144 | 644.24 µs | 700.05 µs | 645.88 µs | **613.67 µs** | 1.05 |
| 524288 | 1.57 ms | 2.02 ms | 1.53 ms | **1.47 ms** | 1.07 |
| 1000000 | 6.75 ms | 5.21 ms | 4.26 ms | **4.10 ms** | 1.64 |
| 1048576 | 6.87 ms | 5.23 ms | **4.02 ms** | 4.32 ms | 1.71 |
| 2097152 | 18.19 ms | 12.98 ms | **9.70 ms** | 10.10 ms | 1.88 |
| 4194304 | 39.75 ms | 26.07 ms | **22.91 ms** | 23.93 ms | 1.74 |

*   **Summary (otfft-rs against the fastest of the four, geometric mean):** complex 1.43x for powers of two (1.01x to 2.37x), 1.77x for
    the smooth lengths, 1.68x for the primes; real 1.65x for powers of two (1.04x to 3.46x), 1.74x for the smooth lengths. Against each
    library separately (geometric mean over all lengths, complex): 1.38x the time of the C++ library, 1.33x of RustFFT, 1.29x of FFTW;
    real: 1.48x of the C++ library, 1.37x of `realfft`, 1.58x of FFTW. `otfft-rs` is the fastest of the four at no length. The fastest
    complex is the C++ library at 15 lengths, RustFFT at 9 and FFTW at 7; real: the C++ library at 14, `realfft` at 5, FFTW at 9.
*   **Where the gap is (otfft-rs / fastest):** complex: 1.01x at 16, 1.04x at 2^18, 1.08x at 4096, 1.13x to 1.14x at 2^16 and 2^17, 1.2x to
    1.5x for 4, 8, 32, 256, 2048, 8192 to 2^15 and 2^19; 1.5x to 1.9x for 64, 128, 512, 1024, the smooth lengths and primes, 2^20 to
    2^22, and 2.4x at N = 2 (3.0 ns for RustFFT, whose call has nothing to check). Real: 1.04x to 1.11x for 2^15 to 2^19, 8192
    at 1.16x; 1.3x to 2.0x for 64, 512 to 2^14, the smooth lengths and 2^20 to 2^22 (1.7x to 1.9x); 2.5x to 3.5x for 2 to 32, 2.0x for
    128 and 256 (the call overhead of `RealFft` and its split).
*   **Not claimed:** why a library is faster at a length (the C++ and FFTW sources were not read or profiled for this); results on
    another CPU or with more than one thread.


B45: mixed radix with radix 8 and the power of two first
--------------------------------------------------------
*   **Machine, compiler:** as B44. `cargo bench --features fftw --bench four_way -- --lib otfft-rs --kinds complex,real --sizes smooth,prime`, two
    passes, the faster of the two. "Before" and the other libraries are the columns of B44 (same method, an earlier run on the same machine).

| N | before (B44) | after | after / before | best of C++, RustFFT, FFTW (B44) | after / best |
|--:|-------------:|------:|---------------:|---------------------------------:|-------------:|
| 480 | 1.34 µs | 1.23 µs | 0.91 | 735 ns (C++) | 1.67 |
| 1000 | 3.42 µs | 2.90 µs | 0.85 | 1.85 µs (C++) | 1.57 |
| 3000 | 11.12 µs | 10.79 µs | 0.97 | 6.52 µs (FFTW) | 1.66 |
| 10080 | 42.87 µs | 37.71 µs | 0.88 | 24.82 µs (C++) | 1.52 |
| 100000 | 504 µs | 497 µs | 0.99 | 318 µs (C++) | 1.56 |
| 1000000 | 19.26 ms | 17.27 ms | 0.90 | 10.01 ms (C++) | 1.72 |

*   **Primes (Bluestein) were not changed** (12.5 µs, 238 µs, 2.9 ms for 1009, 10007, 100003). The real FFT with a mixed half: 952 ns,
    2.02 µs, 6.94 µs, 23.5 µs, 285 µs and 6.56 ms for 480 to 10^6, which is within 5% of B44 except 100000 (0.93x) and 1000
    (0.96x); not a clear gain.
*   **Profile (perf, cycles per call at 480 before the change):** the first stage 34%, radix 4 25%, radix 3 24%, radix 2 9%, the copy
    of the result 5%; at 1000 radix 5 47% and the first stage 29%. Cycles per call after: 480 5260 (was 5750 with the
    unrolled butterflies and 5900 before), 1000 12250 (13570, 15070), 10080 154.6K (174K).


B46: two-phase transform for the mixed radix
--------------------------------------------
*   **Machine, compiler:** as B44 (AMD Ryzen 9 3900X, rustc 1.100.0, one thread). Commands: `cargo bench --features fftw --bench four_way -- --lib
    otfft-rs --kinds complex,real --sizes smooth`; for the A/B, a program that times `ComplexFft::new(n).with_threads(0)` (plain plan) and
    `with_threads_from(1, 0)` (two-phase) in turn, the best of 4 rounds of 10 calls, complex forward, unscaled.

| N | before (B45) | after | after / before | best of C++, RustFFT, FFTW (B44) | after / best |
|--:|-------------:|------:|---------------:|---------------------------------:|-------------:|
| 100000 | 497 µs | 485 µs | 0.98 (plain plan, same code) | 318 µs (C++) | 1.53 |
| 1000000 | 17.27 ms | 13.41 ms | 0.78 | 10.01 ms (C++) | 1.34 |

*   **A/B of the two plans (ms, plain / two-phase):** 100000: 0.48 / 1.01; 250000: 1.30 / 2.51; 400000: 2.91 / 5.71; 480000: 4.79 / 6.38;
    518400: 6.42 / 5.77 (6.19 / 7.36 in an earlier run: the edge); 540000: 6.87 / 6.14; 720000: 12.69 / 8.74; 1000000: 17.08 / 13.32; 2000000:
    43.62 / 34.04; 2500000: 55.79 / 41.57; 4000000: 91.41 / 70.24; 5000000: 110.89 / 90.83; 6000000: 138.22 / 114.83; 8000000: 184.07 / 231.01;
    10^7: 235.36 / 234.64; 1.6 10^7: 379.92 / 393.88. The range of D60 follows from this.
*   **Real FFT:** 10^6 (half transform of 500,000, outside the range) 6.45 ms against 6.56 ms in B45 (noise); 2 10^6 is in the range (test
    `the_real_fft_of_two_million_reads_the_input_in_phase_1_and_matches_the_direct_sum`), not measured.
*   **Not claimed:** the same gain on another CPU (the cache sizes set where it pays), or with threads.


B47: AVX2 phase 2 for the mixed two-phase transform
---------------------------------------------------
*   **Machine, compiler:** as B46. Same A/B program as B46 (best of 8 rounds of 10 calls, complex forward, unscaled); `cargo bench --features fftw
    --bench four_way -- --lib otfft-rs --kinds complex,real --sizes smooth` for the table.

| N | plain plan | two-phase, B46 code | two-phase, gather order only | two-phase, with `twiddle_row` |
|--:|-----------:|--------------------:|-----------------------------:|------------------------------:|
| 540000 | 7.0 ms | 6.15 ms | not run | 6.0 ms |
| 720000 | 12.7 ms | 9.03 ms | not run | 8.3 ms |
| 1000000 | 17.3 ms | 13.72 ms | 12.5 to 12.9 ms | 11.55 ms |
| 2000000 | 44.1 ms | 33.82 ms | not run | 30.5 to 31.1 ms |
| 5000000 | 111 ms | 92.71 ms | 83.8 to 84.6 ms | 80.9 to 81.1 ms |

*   **four_way (otfft-rs, complex, smooth):** 10^6 11.72 ms (13.41 ms in B46; 17.27 ms in B45; best of C++, RustFFT, FFTW 10.01 ms in B44, so
    1.17x); 100000 491 µs (485 µs in B46, plain plan: noise). Real FFT 10^6 6.46 ms (half transform outside the range).
*   **Profile at 10^6 (perf, cycles by function):** `run` 37%, radix-5 stages 27%, first radix-8 stage 19%, `twiddle_row` 14%; was 56%, 24%, 17%
    before (B46 code).
*   **Not claimed:** the same gain on another CPU; the C++ library was not re-run for this entry.


B48: the split of the mixed two-phase transform, and the range
--------------------------------------------------------------
*   **Machine, compiler:** as B46 (one thread). A/B program as B47 (best of 6 to 8 rounds of 5 to 10 calls), and for the splits a program that
    forces `M` (a temporary environment variable in `split`, not kept) and times `with_threads_from(1, 0)`.
*   **Lower edge (plain / two-phase, ms, with `twiddle_row`):** 100000: 0.47 / 0.92; 150000: 0.71 / 1.35; 200000: 1.03 / 1.83; 250000: 1.26 / 2.36;
    300000: 1.73 / 2.83; 360000: 2.32 / 3.39; 400000: 2.93 / 5.29; 450000: 3.86 / 4.55; 480000: 4.81 / 6.53; 504000: 5.11 / 5.17; 518400: 6.14 / 5.33.
*   **Every split (ms, `M x R`):** 540000 default 720 x 750 6.05, best 500 x 1080 5.5; 720000 default 800 x 900 8.4 (best 8.4); 10^6 1000 x 1000 11.7
    (best, 800 x 1250 13.2); 2000000 default 1250 x 1600 30.4, best 800 x 2500 27.7; 5000000 default 2000 x 2500 83.7, best 800 x 6250 74.2;
    6400000 default 2500 x 2560 180, best 4000 x 1600 105.7, worst 255.9; 8000000 default 2560 x 3125 225, best 4000 x 2000 133.9, worst 242.
*   **Before the rule (D60 split) / with it, two-phase ms:** 6400000: 178 / 117 (plain 150); 8000000: 221 / 152 (plain 187); 6000000 99.5, 7000000 120,
    9000000 164, 10^7 209 with it (plain 139, 158, 206, 234); 3145728: no split, plain plan (the forced split took 83 against 69 ms).
*   **Larger (plain / two-phase, with the rule):** 12000000: 281.5 / 237.6; 14400000: 343 / 292.6; 16000000: 379 / 336; 20000000: 468 / 445; 25000000:
    575 / 584; 30000000: 781 / 693.
*   **Not claimed:** the cause of the slow splits (a cache-set hypothesis, D62); results on another CPU; lengths with a split not measured.


B49: the first mixed stage, constant direction
----------------------------------------------
*   **Machine, compiler:** as B44 (one thread). `cargo bench --features fftw --bench four_way -- --lib otfft-rs --kinds complex,real --sizes smooth,prime`, two passes, the
    faster of the two; "before" is the run after PR 63 (the same method, the faster of two passes); the other libraries are from that run
    (the C++ library, RustFFT, FFTW; not re-run, the machine was the same).
*   **Complex, smooth:**

| N | before | after | after / before | best of the others | after / best |
|--:|-------:|------:|---------------:|-------------------:|-------------:|
| 480 | 1.24 µs | 0.95 µs | 0.77 | 0.71 µs (FFTW) | 1.34 |
| 1000 | 2.80 µs | 2.41 µs | 0.86 | 1.78 µs (C++) | 1.35 |
| 3000 | 10.26 µs | 9.05 µs | 0.88 | 6.27 µs (FFTW) | 1.44 |
| 10080 | 35.4 µs | 30.9 µs | 0.87 | 24.5 µs (C++) | 1.26 |
| 100000 | 491 µs | 446 µs | 0.91 | 317 µs (C++) | 1.41 |
| 1000000 | 11.62 ms | 10.96 ms | 0.94 | 9.94 ms (RustFFT) | 1.10 |

*   **Real, smooth:** 480 0.92 to 0.80 µs (best other 0.45, FFTW: 1.77x), 1000 1.96 to 1.78 (1.14, C++: 1.56x), 3000 6.75 to 6.21 (4.02: 1.54x), 10080 22.9 to 19.8
    (14.9: 1.33x), 100000 285 to 258 (201: 1.28x), 10^6 6.39 to 5.94 ms (4.18, FFTW: 1.42x).
*   **Primes (Bluestein, complex):** 1009 12.7 µs, 10007 243 µs, 100003 2.90 ms (B45: 12.5, 238, 2.9): unchanged, as expected (the padded length is a power of two).
*   **Steps (the `mixn` A/B, µs, forward, 480 / 1000 / 3000 / 10080 / 100000):** before 1.25 / 3.00 / 10.98 / 37.05 / 507; constant direction 1.16 / 2.81 / 10.26 / 34.6 /
    484; and the twiddle pair from two loads 1.03 / 2.57 / 9.47 / 32.5 / 460; and pointer loads 0.98 / 2.51 / 9.3 / 31.7 / 435.
*   **Not claimed:** the same gain on another CPU; the C++ library was not re-run for this entry.


B50: Bluestein with a smooth padded length
------------------------------------------
*   **Machine, compiler:** as B44 (one thread). A/B program: `ComplexFft::new(n)` forward, unscaled, in place, input refilled after each call, the best of 7 rounds of
    at least 5 calls (`BL_PAD` forced the padded length in the experiment program, not kept). `cargo bench --features fftw --bench four_way -- --lib otfft-rs
    --kinds complex,real --sizes prime,smooth` for the four-way table.
*   **Smooth candidates (µs) against the power of two:** 1009: 2048 13.0, 2025 16.1; 2003: 4096 25.0, 4032 30.1; 3001: 8192 60.1, 6048 44.9; 5003: 16384 118.0, 10080 81.7;
    10007: 32768 252.8, 20160 178.4, 21504 222.4; 20011: 65536 514, 40320 392; 50021: 131072 1263, 100352 1387 (the smallest smooth: slower), 103680 1058, 100800 1083;
    100003: 262144 3102, 200704 3624, 215040 3261, 201600 2406, 210000 2478; 70001: 262144 2945, 140625 1704, 141120 1575, 147456 1961; 140009: 524288 12053, 282240 3961
    (best of all), 291600 4229, 296352 4361, 281250 4827, 294912 5722, 301056 5895, 313600 6409, 307200 5653; 300007: 1048576 35307, 600250 16501, 602112 20020.
*   **The rule of D64 against the power of two (µs, ratio new / power of two):** 1009 13.3 / 12.8 (1.04, the same length: noise); 1511 21.9 / 24.4 (0.90); 2003 24.5 / 24.9 (0.98);
    3001 44.9 / 60.2 (0.75); 4099 71.7 / 116.4 (0.62); 5003 81.3 / 116.9 (0.70); 6007 102.1 / 118.8 (0.86); 8009 125.5 / 123.9 (1.01, same length);
    10007 174.4 / 261.5 (0.67); 12007 217.0 / 269.6 (0.80); 16001 274.5 / 264.3 (1.04, same length); 20011 380.6 / 526.0 (0.72); 30011 544.9 / 540.6 (1.01, same length);
    40009 1037 / 1244 (0.83); 50021 1076 / 1291 (0.83); 70001 1568 / 3007 (0.52); 100003 2375 / 3309 (0.72); 140009 3935 / 12193 (0.32); 200003 8847 / 12716 (0.70);
    300007 16576 / 35549 (0.47).
*   **Four-way (otfft-rs, complex, primes):** 1009 12.7 µs (B45: 12.5), 10007 166 µs (238), 100003 2.18 ms (2.9). Best of the others from B44 (not re-run): 7.7 µs, 135 µs, 1.82 ms,
    so 1.65x, 1.23x and 1.20x (were 1.6x, 1.8x, 1.6x). Smooth lengths unchanged (1000: 2.42 µs, 100000: 440 µs, 10^6: 11.27 ms).
*   **Not claimed:** the same factors on another CPU; the C++ library and RustFFT were not re-run for this entry; the real FFT of lengths through Bluestein.


B51: SSE2 stages for the mixed radix
------------------------------------
*   **Machine, compiler:** as B44 (AMD Ryzen 9 3900X, one thread, rustc 1.100.0). `ComplexFft::with_isa(n, isa)` forward, unscaled, in place, input refilled every 16 calls, the best of 9 rounds of
    about 2x10^7 / n calls; the isa is asked for, so the CPU's AVX2 is not used by the `Sse2` and `Scalar` plans. Program: a scratch binary that loops over the three sets (not in the repository).
*   **Time (µs), ratio to `Scalar`:**

    | n | Scalar | Sse2 | Avx2 | Sse2 / Scalar | Avx2 / Scalar |
    |--:|-------:|-----:|-----:|--------------:|--------------:|
    | 6 | 0.067 | 0.041 | 0.034 | 0.60 | 0.51 |
    | 12 | 0.058 | 0.057 | 0.053 | 0.98 | 0.90 |
    | 24 | 0.111 | 0.104 | 0.069 | 0.94 | 0.62 |
    | 48 | 0.234 | 0.209 | 0.137 | 0.89 | 0.59 |
    | 96 | 0.523 | 0.441 | 0.217 | 0.84 | 0.41 |
    | 240 | 1.320 | 1.129 | 0.508 | 0.86 | 0.39 |
    | 480 | 2.923 | 2.438 | 0.988 | 0.83 | 0.34 |
    | 1000 | 6.329 | 5.483 | 2.398 | 0.87 | 0.38 |
    | 1008 | 6.879 | 5.872 | 2.528 | 0.85 | 0.37 |
    | 3000 | 22.87 | 19.80 | 9.02 | 0.87 | 0.39 |
    | 3375 | 26.33 | 23.48 | 11.38 | 0.89 | 0.43 |
    | 5040 | 40.13 | 34.49 | 14.52 | 0.86 | 0.36 |
    | 10080 | 87.80 | 74.89 | 32.19 | 0.85 | 0.37 |
    | 50000 | 514.1 | 431.5 | 205.8 | 0.84 | 0.40 |
    | 100000 | 1118 | 972 | 451 | 0.87 | 0.40 |
    | 1000000 | 17472 | 17398 | 11092 | 1.00 | 0.63 |

*   **Not claimed:** a CPU without AVX2 (the Sse2 plans here run on a CPU with AVX2); NEON; the inverse direction (checked for the bits, not timed); the C++ library, RustFFT and FFTW were not re-run.



B52: noise of the benchmark app with and without pinning the measuring thread
-----------------------------------------------------------------------------
*   **Machine:** Intel Core Ultra 7 268V (8 cores, no SMT, AVX2, no AVX-512), Windows 11 Enterprise, AC power, power plan *Ultimate Performance*, with VS Code, Firefox and OneDrive running (the background load was not controlled, so the numbers vary from run to run).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** `otfft-bench run --preset standard [--no-pin] --out FILE` (348 rows, 0 wrong results each run). A row is noisy when the samples without the smallest and the largest differ by more than 10% of the median (D76).
*   **Rows flagged noisy, of 348:**

    | run | pinned and raised (default) | `--no-pin` |
    |----:|----------------------------:|-----------:|
    | 1 | 33 | 44 |
    | 2 | 4 | 85 |
    | an earlier unpinned run (the rule applied afterwards to its samples) | | 107 |

*   **Before the change, by hand** (`start /high /affinity 1` around a scratch program, the first rule: all 7 samples within 10%): 181 of 348 unpinned, 50 and 63 pinned and at high priority; in a scratch program with 20 ms samples and 7 repeats of `ComplexFft::new` at N = 4096 and 65536, the spread was 30% to 97% unpinned and 3% to 5% pinned and at high priority; pinning alone about 5%, priority alone 7% to 9%.
*   **Not claimed:** other machines, other operating systems (the Linux and macOS paths were not run), whether the pinned core is a performance or an efficiency core (not recorded), the cause of the remaining noisy rows.


B53: run time and size of the Profile preset of the benchmark app
-----------------------------------------------------------------
*   **Machine:** Intel Core Ultra 7 268V (8 cores, no SMT, AVX2, no AVX-512), Windows 11 Enterprise, AC power, with VS Code, Firefox and OneDrive running (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** `otfft-bench run --preset profile --out FILE` (D82), one run, pinned and raised priority except for the thread rows.
*   **Result:** 2 minutes 45 seconds; 1119 rows, 0 wrong; 42 flagged noisy (37 on one thread, 5 on 2, 4 and 8 threads). Rows: otfft-rs on `avx2` 288 (the detected set: `new`, every class), `avx2fma` 247, `scalar` 256, `sse2` 256, threads 2, 4 and 8 at 2^19 to 2^22 on `avx2` 4 each, RustFFT 34, `realfft` 26.
*   **Not claimed:** the time on other machines or with FFTW and the C++ library on (each adds its own planning time, FFTW's `FFTW_MEASURE` the most); the speed of any instruction set or thread count (the file has the numbers; nothing is concluded here).

B54: run time of the Profile preset with threaded rows of every class, the C++ OTFFT and FFTW
---------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** `otfft-bench run --preset profile --fftw --cpp-lib libotfft_c.so --out FILE` (C++ OTFFT `v11.6.0-rc3`, system FFTW 3.3.10; D86), one run, pinned except for the thread rows.
*   **Result:** 15 minutes 46 seconds; 1467 rows, 0 wrong; 91 flagged noisy. 240 rows on 2, 4, 8, 16 and 24 threads at 2^19 to 2^22: otfft-rs 120 of an explicit class and 80 of a default class (`new` and the other instruction sets), C++ OTFFT 20, FFTW 20.
*   **Not claimed:** the time on other machines; the speed of any library or thread count (nothing is concluded here).

B55: the real FFT on threads (`RealFft::with_threads`, D98)
-----------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept) calling `otfft_bench_core::run::measure_scoped` for the one-thread row (`RealFft::new(n)`, not pinned) and `real_thread_rows` for the others, 50 ms samples, 7 samples each; forward, `fwd0`, results checked against `realfft`.
*   **Result** (median, and the speed-up over one thread; one row flagged noisy):

    | N | 1 thread | 2 | 4 | 8 | 12 | 24 |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 7.36 ms | 5.60 ms, 1.31x | 4.37 ms, 1.68x | 3.89 ms, 1.89x | 3.63 ms, 2.03x | 4.11 ms, 1.79x |
    | 2^21 | 19.7 ms | 13.8 ms, 1.42x (noisy) | 9.48 ms, 2.08x | 7.69 ms, 2.56x | 7.27 ms, 2.70x | 8.37 ms, 2.35x |
    | 2^22 | 39.8 ms | 32.1 ms, 1.24x | 24.2 ms, 1.64x | 20.4 ms, 1.95x | 18.0 ms, 2.21x | 20.2 ms, 1.98x |
    | 2^23 | 93.2 ms | 74.7 ms, 1.25x | 57.2 ms, 1.63x | 47.4 ms, 1.97x | 44.6 ms, 2.09x | 45.1 ms, 2.07x |

*   **Not claimed:** other machines; the inverse transform; how this compares with FFTW or the C++ library on threads (not timed for the real transform). The split step stays on one thread, which is part of why the speed-up stays near 2x.

B56: the real FFT on threads, otfft-rs and FFTW (D101)
------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. FFTW `fftw-3.3.10-sse2-avx` (the system's, with `libfftw3_threads`), `FFTW_MEASURE`.
*   **Command:** a scratch example (not kept) calling `otfft_bench_core::run::measure_scoped` for one thread and `real_thread_rows` with FFTW loaded for 4 and 12 threads, 50 ms samples, 7 samples each; forward, results checked against `realfft`; one run, none flagged noisy.
*   **Result** (median):

    | N | otfft-rs 1 | FFTW 1 | otfft-rs 4 | FFTW 4 | otfft-rs 12 | FFTW 12 |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 7.54 ms | 4.62 ms | 4.82 ms | 2.48 ms | 3.88 ms | 2.29 ms |
    | 2^21 | 18.5 ms | 10.6 ms | 9.62 ms | 7.81 ms | 7.99 ms | 6.27 ms |
    | 2^22 | 39.8 ms | 24.9 ms | 24.3 ms | 13.5 ms | 17.3 ms | 12.7 ms |

*   **Not claimed:** other machines; the inverse transform; the C++ OTFFT (not timed on threads for the real transform). otfft-rs writes all N bins and FFTW N/2 + 1 (RFFT-1), which is part of the difference.

B57: the real FFT on threads, otfft-rs, the C++ OTFFT and FFTW (D102)
---------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT `v11.6.0-rc3` (`libotfft_c.so`, the release's Linux build, backend `AUTO`), FFTW `fftw-3.3.10-sse2-avx` with `libfftw3_threads`.
*   **Command:** a scratch example (not kept) calling `otfft_bench_core::run::measure_scoped` for one thread and `real_thread_rows` with both libraries loaded for 4 and 12 threads, 50 ms samples, 7 samples each; forward (`fwd0`, FFTW r2c), results checked against `realfft`; one run, none flagged noisy.
*   **Result** (median):

    | N | threads | otfft-rs | C++ OTFFT | FFTW |
    |--:|--:|--:|--:|--:|
    | 2^20 | 1 | 7.59 ms | 5.25 ms | 4.88 ms |
    | 2^20 | 4 | 5.01 ms | 2.20 ms | 2.52 ms |
    | 2^20 | 12 | 3.95 ms | 1.86 ms | 2.18 ms |
    | 2^21 | 1 | 18.6 ms | 12.4 ms | 10.3 ms |
    | 2^21 | 4 | 9.91 ms | 5.60 ms | 7.15 ms |
    | 2^21 | 12 | 8.22 ms | 4.68 ms | 6.03 ms |
    | 2^22 | 1 | 42.4 ms | 28.7 ms | 24.7 ms |
    | 2^22 | 4 | 23.7 ms | 12.6 ms | 12.5 ms |
    | 2^22 | 12 | 18.8 ms | 10.8 ms | 14.8 ms |

*   **Not claimed:** other machines; the inverse transform; why the C++ library gains more from threads. FFTW writes N/2 + 1 bins, the other two N (RFFT-1).

B58: the split steps of the real FFT on threads (D106)
------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept): `RealFft::new(n).with_threads(t)`, median of 21 calls of `process_fwd` and of `process_inv` (the inverse with a copy of the spectrum before each call, as it destroys its input), no scale; built before and after the change and run alternately, two runs each (before, before, after, after).
*   **Result** (mean of the two runs, ms; the ratio is after / before):

    | N | threads | fwd before | fwd after | ratio | inv before | inv after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 4 | 4.82 | 4.41 | 0.92 | 7.33 | 6.23 | 0.85 |
    | 2^20 | 12 | 3.87 | 3.01 | 0.78 | 6.12 | 5.48 | 0.90 |
    | 2^21 | 4 | 10.45 | 9.05 | 0.87 | 14.86 | 14.06 | 0.95 |
    | 2^21 | 12 | 8.40 | 6.45 | 0.77 | 12.24 | 11.04 | 0.90 |
    | 2^22 | 4 | 26.24 | 25.86 | 0.99 | 35.51 | 35.34 | 1.00 |
    | 2^22 | 12 | 18.29 | 17.22 | 0.94 | 29.43 | 28.93 | 0.98 |

    One thread is the same code as before (in one piece): 7.04 to 7.20 ms at 2^20, 18.1 to 20.9 ms at 2^21, 39.9 to 45.0 ms at 2^22 across the four runs, so the noise between runs is up to about 10%.
*   **Also seen** (the same example before the change, timing the complex transform of N/2 on the same threads, with a copy): at 2^20 on 12 threads 2.86 ms of the 3.74 ms of the forward transform; the half transform gains 2.0x from 12 threads (5.73 to 2.86 ms).
*   **Not claimed:** other machines; the C++ OTFFT on the same build (B57 has its numbers from another run); the cause of the remaining gap at 2^21 and 2^22.

B59: the two-phase transform in one scope with a barrier (D107)
---------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept): `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward, and `RealFft::new(n).with_threads(t)` `process_fwd`, no scale, median of 31 calls; built before and after the change and run alternately, two runs each (after, before, after, before).
*   **Result** (mean of the two runs, ms; the ratio is after / before):

    | N | threads | complex before | complex after | ratio | real fwd before | real fwd after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 4 | 3.84 | 3.81 | 0.99 | | | |
    | 2^19 | 12 | 2.21 | 1.91 | 0.87 | | | |
    | 2^20 | 4 | 7.27 | 6.71 | 0.92 | 4.46 | 4.36 | 0.98 |
    | 2^20 | 12 | 3.90 | 3.41 | 0.88 | 2.98 | 2.73 | 0.92 |
    | 2^21 | 4 | 17.90 | 17.07 | 0.95 | 9.05 | 8.97 | 0.99 |
    | 2^21 | 12 | 9.36 | 9.16 | 0.98 | 6.29 | 5.83 | 0.93 |

    One thread (the two-phase transform on the calling thread, which runs the new code too but starts no thread): before 5.02, 14.91, 31.20 ms, after 5.11, 14.58, 29.02 ms at 2^19, 2^20, 2^21 (ratios 1.02, 0.98, 0.93). The two runs of one build differ by up to 5% (15.33 and 14.50 ms at 2^20, before), so the ratios at 4 threads and on one thread are within the noise.
*   **Also seen** (scratch timers inside the earlier code, not kept): at 2^20 on 12 threads, of 3.83 ms, the last thread started 0.37 ms late in phase 1 and 0.33 ms in phase 2, the row lists took 0.10 ms per phase, and an empty `thread::scope` of 12 threads took 0.31 ms (2 threads 47 us, 24 threads 0.46 ms). 24 threads were slower than 12 at 2^19 to 2^21.
*   **Not claimed:** other machines; the inverse transform; 2, 8 and 24 threads after the change.

B60: the threads of a two-phase plan kept and on their own cores (D108)
-----------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, siblings `n` and `n + 12`, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** the scratch example of B59 (not kept), with 1, 4, 12 and 24 threads: `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward and `RealFft::new(n).with_threads(t)` `process_fwd`, no scale, median of 31 calls; built before (D107) and after and run alternately, four runs each.
*   **Result** (mean of the four runs, ms, the range in brackets; the ratio is after / before):

    | N | threads | complex before | complex after | ratio | real fwd before | real fwd after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 4 | 3.80 | 2.36 | 0.62 | | | |
    | 2^19 | 12 | 1.94 | 1.66 | 0.85 | | | |
    | 2^19 | 24 | 2.28 | 1.70 | 0.75 | | | |
    | 2^20 | 4 | 6.75 | 5.90 | 0.87 | 4.34 | 3.47 | 0.80 |
    | 2^20 | 12 | 3.44 | 2.19 (1.83 to 2.56) | 0.64 | 2.73 | 2.11 | 0.77 |
    | 2^20 | 24 | 3.68 | 2.52 | 0.68 | 3.20 | 2.58 | 0.81 |
    | 2^21 | 4 | 16.50 | 16.00 | 0.97 | 8.92 | 7.62 | 0.85 |
    | 2^21 | 12 | 9.41 | 7.53 | 0.80 | 5.96 | 4.74 | 0.80 |
    | 2^21 | 24 | 10.10 | 9.01 | 0.89 | 6.86 | 5.77 | 0.84 |

    One thread starts no thread and is the same code: 0.95x to 1.02x, the noise.
*   **Also seen:** the pool without pinning (four runs each against D107, same example): 4 threads 0.64x to 0.75x, 24 threads 0.81x to 0.96x, 12 threads 0.95x to 0.99x except 2^20 with 1.15x (2.72 to 4.60 ms). 101 calls per plan at 2^20 on 12 threads, six plans, reading the CPU of each thread from `/proc/self/task`: without pinning, median 2.35 to 2.55 ms for the plans with no two threads on one core and 2.80 to 3.64 ms for those with one or two pairs; with a spin of 200 us before sleeping the same; pinned, no pair shared a core and the median was 1.93 to 2.16 ms.
*   **Not claimed:** other machines, Windows (only compiled), macOS (not pinned); the inverse transform; why 4 pinned threads gain less than 4 unpinned ones.

B61: the split steps of the real FFT on the kept threads (D109)
---------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept): `RealFft::new(n).with_threads(t)`, median of 31 calls of `process_fwd` and of `process_inv` (the inverse with a copy of the spectrum before each call, timed with it), no scale; built before (D108) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | N | threads | fwd before | fwd after | ratio | inv before | inv after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 4 | 3.40 | 3.29 | 0.97 | 6.28 | 5.42 | 0.86 |
    | 2^20 | 12 | 2.07 | 2.06 | 1.00 | 4.49 | 4.06 | 0.90 |
    | 2^20 | 24 | 2.47 | 2.17 | 0.88 | 4.99 | 4.07 | 0.82 |
    | 2^21 | 4 | 7.93 | 8.40 | 1.06 | 13.78 | 13.52 | 0.98 |
    | 2^21 | 12 | 4.96 | 4.40 | 0.89 | 10.04 | 9.16 | 0.91 |
    | 2^21 | 24 | 5.49 | 5.06 | 0.92 | 11.10 | 10.46 | 0.94 |
    | 2^22 | 4 | 21.99 | 23.38 | 1.06 | 30.69 | 31.63 | 1.03 |
    | 2^22 | 12 | 14.23 | 14.06 | 0.99 | 24.38 | 22.74 | 0.93 |
    | 2^22 | 24 | 15.48 | 14.62 | 0.94 | 26.31 | 24.21 | 0.92 |

    The forward on 4 threads at 2^21: 7.90 to 7.94 ms before, 8.37 to 8.45 ms after, so that loss is not noise; at 2^22 the runs overlap more (21.2 to 22.5 and 22.7 to 23.8 ms).
*   **Not claimed:** other machines; the cause of the loss on 4 threads.

B62: the kept threads on cores chosen across the cache groups (D110)
--------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores in 4 groups of 3 that share 16 MB of L3, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** the scratch examples of B60 and B61 (not kept): the complex transform and the real forward transform on 1, 4, 12 and 24 threads, and the real forward and inverse on 4, 12 and 24, median of 31 calls; built before (D109) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | N | threads | complex before | after | ratio | real fwd before | after | ratio | real inv before | after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 4 | 2.37 | 2.52 | 1.06 | | | | | | |
    | 2^19 | 12 | 1.63 | 1.69 | 1.03 | | | | | | |
    | 2^20 | 4 | 5.99 | 3.96 | 0.66 | 3.51 | 2.67 | 0.76 | 5.53 | 4.78 | 0.86 |
    | 2^20 | 12 | 2.43 | 2.10 | 0.87 | 2.07 | 2.09 | 1.01 | 3.99 | 4.09 | 1.03 |
    | 2^20 | 24 | 2.45 | 2.44 | 1.00 | 2.12 | 2.09 | 0.99 | 4.00 | 3.98 | 1.00 |
    | 2^21 | 4 | 15.95 | 12.22 | 0.77 | 8.38 | 6.33 | 0.76 | 13.26 | 10.28 | 0.78 |
    | 2^21 | 12 | 7.44 | 7.58 | 1.02 | 4.48 | 4.35 | 0.97 | 8.88 | 8.96 | 1.01 |
    | 2^21 | 24 | 9.04 | 9.24 | 1.02 | 5.26 | 5.02 | 0.95 | 10.01 | 9.85 | 0.98 |
    | 2^22 | 4 | | | | 22.89 | 17.75 | 0.78 | 31.32 | 25.98 | 0.83 |
    | 2^22 | 12 | | | | 13.18 | 13.37 | 1.02 | 21.40 | 22.42 | 1.05 |

    The real forward of the complex example (first table of the run) agrees: 0.79x at 2^20 and 0.74x at 2^21 on 4 threads. On 12 and 24 threads the runs of one build overlap those of the other (for example 2.31 to 2.54 and 1.86 to 2.26 ms at 2^20 on 12); one thread is the same code (0.98x to 1.01x).
*   **Also seen:** the first try, the chosen cores also handed out across the groups (three runs each, same examples): 4 threads as above (0.65x to 0.89x), but 1.08x to 1.16x on 12 and 24 threads at 2^19 and 2^20.
*   **Not claimed:** other machines, Windows (only compiled); why 2^19 on 4 threads prefers one group (likely its 8 MB fitting one L3).

B63: otfft-rs, the C++ OTFFT and FFTW on 1 to 24 threads after D107 to D110
----------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at 8b9a29a (D110). C++ OTFFT `v11.6.0-rc3` (`libotfft_c.so`, the release's Linux build, backend `AUTO`), FFTW `fftw-3.3.10-sse2-avx` with `libfftw3_threads`.
*   **Command:** a scratch example (not kept) calling `otfft_bench_core::run::measure_scoped` for one thread and `thread_rows` / `real_thread_rows` with both libraries loaded for 4, 12 and 24 threads, 50 ms samples, 7 samples each; forward (`fwd0`, FFTW r2c for the real transform), results checked against RustFFT and `realfft`; two runs. None wrong; 8 of 168 rows flagged noisy (UI-5).
*   **Result** (mean of the two medians, ms; the ratios are otfft-rs / the other library):

    Complex transform:

    | N | threads | otfft-rs | C++ OTFFT | FFTW | / C++ | / FFTW |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 1 | 5.04 | 4.44 | 4.95 | 1.14 | 1.02 |
    | 2^19 | 4 | 2.51 | 1.62 | 1.67 | 1.55 | 1.51 |
    | 2^19 | 12 | 1.53 | 1.30 | 1.21 | 1.18 | 1.27 |
    | 2^19 | 24 | 1.64 | 1.29 | 1.06 | 1.27 | 1.55 |
    | 2^20 | 1 | 16.14 | 9.15 | 12.19 | 1.76 | 1.32 |
    | 2^20 | 4 | 4.03 | 2.68 | 3.89 | 1.50 | 1.04 |
    | 2^20 | 12 | 2.01 | 1.68 | 3.65 | 1.19 | 0.55 |
    | 2^20 | 24 | 2.31 | 1.90 | 3.33 | 1.21 | 0.69 |
    | 2^21 | 1 | 30.66 | 18.79 | 26.17 | 1.63 | 1.17 |
    | 2^21 | 4 | 12.20 | 7.21 | 9.50 | 1.69 | 1.28 |
    | 2^21 | 12 | 7.90 | 5.61 | 7.45 | 1.41 | 1.06 |
    | 2^21 | 24 | 8.90 | 5.70 | 7.54 | 1.56 | 1.18 |
    | 2^22 | 1 | 71.31 | 38.72 | 53.88 | 1.84 | 1.32 |
    | 2^22 | 4 | 29.97 | 14.34 | 20.54 | 2.09 | 1.46 |
    | 2^22 | 12 | 22.48 | 11.42 | 18.72 | 1.97 | 1.20 |
    | 2^22 | 24 | 22.23 | 10.97 | 20.06 | 2.03 | 1.11 |

    Real transform (otfft-rs and the C++ OTFFT write N bins, FFTW N/2 + 1, RFFT-1):

    | N | threads | otfft-rs | C++ OTFFT | FFTW | / C++ | / FFTW |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 1 | 7.68 | 5.08 | 4.33 | 1.51 | 1.77 |
    | 2^20 | 4 | 2.55 | 2.21 | 2.26 | 1.16 | 1.13 |
    | 2^20 | 12 | 1.93 | 1.81 | 2.13 | 1.06 | 0.90 |
    | 2^20 | 24 | 2.03 | 1.63 | 2.01 | 1.25 | 1.01 |
    | 2^21 | 1 | 18.41 | 12.08 | 10.17 | 1.52 | 1.81 |
    | 2^21 | 4 | 6.17 | 4.98 | 6.06 | 1.24 | 1.02 |
    | 2^21 | 12 | 4.29 | 4.11 | 5.87 | 1.04 | 0.73 |
    | 2^21 | 24 | 5.07 | 4.15 | 5.61 | 1.22 | 0.90 |
    | 2^22 | 1 | 36.65 | 25.25 | 23.67 | 1.45 | 1.55 |
    | 2^22 | 4 | 17.67 | 12.26 | 14.01 | 1.44 | 1.26 |
    | 2^22 | 12 | 13.63 | 10.07 | 12.36 | 1.35 | 1.10 |
    | 2^22 | 24 | 14.41 | 10.16 | 13.08 | 1.42 | 1.10 |

    The two runs differ by up to 28% in a cell (the real transform at 2^22 on 4 threads) and by under 10% in most, so the ratios hold to about 0.1 to 0.2.
*   **Seen:** on 12 threads the real transform takes 1.04x to 1.06x of the C++ OTFFT's time at 2^20 and 2^21 (B57, before D106 to D110: 2.1x at 2^20). On one thread otfft-rs takes 1.45x to 1.84x of the C++ time from 2^20, and at 2^22 about 2x on every thread count, so the gap there is in the one-thread transform, not in the threads.
*   **Not claimed:** other machines; the inverse transform; why the C++ library is faster on one thread from 2^20.

B64: the tiles of a plan from `new` with the class of their length (D111)
-------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** the scratch example of B60 (not kept) at 2^19 to 2^22: `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward and `RealFft::new(n).with_threads(t)` `process_fwd`, no scale, median of 31 calls; built before (`main` at 59e5143) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | N | threads | complex before | after | ratio | real fwd before | after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 1 | 4.96 | 4.95 | 1.00 | | | |
    | 2^20 | 1 | 14.54 | 12.31 | 0.85 | 7.19 | 7.09 | 0.99 |
    | 2^20 | 4 | 3.99 | 3.23 | 0.81 | 2.68 | 2.64 | 0.98 |
    | 2^20 | 12 | 1.83 | 1.86 | 1.02 | 1.99 | 2.04 | 1.03 |
    | 2^21 | 1 | 30.37 | 26.56 | 0.87 | 17.64 | 16.05 | 0.91 |
    | 2^21 | 4 | 12.23 | 11.22 | 0.92 | 6.21 | 5.71 | 0.92 |
    | 2^21 | 12 | 7.77 | 7.57 | 0.97 | 4.43 | 4.34 | 0.98 |
    | 2^22 | 1 | 69.45 | 63.05 | 0.91 | 40.08 | 36.00 | 0.90 |
    | 2^22 | 4 | 30.09 | 27.41 | 0.91 | 18.45 | 18.00 | 0.98 |
    | 2^22 | 12 | 19.71 | 20.57 | 1.04 | 14.97 | 14.12 | 0.94 |
    | 2^22 | 24 | 21.46 | 21.98 | 1.02 | 17.12 | 17.12 | 1.00 |

    At 2^19 the tiles were `Dif4` before too (the class of the plan up to 2^19), and the real FFT of 2^20 uses a half plan of 2^19: both unchanged, as expected. The runs of one build differ by up to about 10% on 12 and 24 threads (for example 19.62 to 22.32 ms at 2^22, after), so those ratios are noise.
*   **Also seen** (scratch timers in the one-thread transform before the change, median of 21 calls): at 2^20, of 15.4 ms, the transforms in the tiles 6.8 ms (0.32 ns per value and stage), gathering into the tiles 2.5 ms, the twiddle factors and gathering of phase 2 3.1 ms, scattering back 2.9 ms; two copies of the data 2.6 ms. Every class at 2^20 / 2^21 / 2^22 as the class of the two-phase transform on one thread: `Dif4` 13.2 / 25.7 / 61.8 ms, `Dif8` 16.3 / 31.3 / 69.5, `Dif16` 15.8 / 34.7 / 80.4, `Dit4` 13.6 / 26.3 / 60.0, `Dit8` 16.0 / 35.8 / 77.1, `Dit16` 17.7 / 46.3 / 112.7; in the cache at 2^13 (ns per value and stage) `Dif4` 0.228, `Dif8` 0.347, `Dit4` 0.235.
*   **Not claimed:** other machines; the inverse transform.

B65: strips placed by the buffers' address, non-temporal stores from 2^21 (D112)
--------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept) at 2^19 to 2^22 on 1, 4 and 12 threads: `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward with `Scale::Length`, with both buffers placed 16 bytes past a 64-byte line (`@16`) and on a line (`@64`); from 2^21 also `RealFft::new(n).with_threads(t)` `process_fwd`, buffers where the allocator puts them; median of 21 calls; built before (`main` at b76905c) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | N | threads | complex @16 before | after | ratio | complex @64 before | after | ratio | real fwd before | after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 1 | 5.05 | 5.03 | 1.00 | 6.98 | 5.11 | 0.73 | | | |
    | 2^19 | 4 | 2.54 | 2.53 | 1.00 | 2.33 | 2.31 | 0.99 | | | |
    | 2^19 | 12 | 1.67 | 1.66 | 0.99 | 1.70 | 1.63 | 0.96 | | | |
    | 2^20 | 1 | 12.45 | 12.51 | 1.00 | 16.64 | 12.59 | 0.76 | | | |
    | 2^20 | 4 | 3.42 | 3.47 | 1.02 | 3.12 | 3.18 | 1.02 | | | |
    | 2^20 | 12 | 2.29 | 2.18 | 0.95 | 2.26 | 2.12 | 0.94 | | | |
    | 2^21 | 1 | 26.03 | 23.41 | 0.90 | 25.47 | 23.03 | 0.90 | 15.74 | 16.04 | 1.02 |
    | 2^21 | 4 | 11.08 | 8.82 | 0.80 | 11.10 | 8.88 | 0.80 | 5.69 | 5.80 | 1.02 |
    | 2^21 | 12 | 7.99 | 5.89 | 0.74 | 7.23 | 6.03 | 0.83 | 4.43 | 4.48 | 1.01 |
    | 2^22 | 1 | 61.55 | 50.08 | 0.81 | 59.15 | 49.12 | 0.83 | 34.31 | 30.07 | 0.88 |
    | 2^22 | 4 | 27.30 | 19.09 | 0.70 | 25.99 | 18.93 | 0.73 | 16.75 | 14.29 | 0.85 |
    | 2^22 | 12 | 19.67 | 12.69 | 0.65 | 16.31 | 11.84 | 0.73 | 13.61 | 12.43 | 0.91 |

    The runs of one build differ by up to about 3% at 2^19 and 2^20 on 1 and 4 threads, and by up to about 15% on 12 threads and at 2^22 (for example 11.70 to 14.34 ms at 2^22 on 12 threads @16, after), so ratios within 0.95 to 1.05 are noise. The real FFT at 2^21 was 1.01x to 1.02x in all three runs.
*   **Also seen** (the same example before this layout, one thread, both phases streamed with the strips at `o = 0`): 18.16 ms at 2^20 against 12.30, 32.27 at 2^21 against 25.91, 72.71 at 2^22 against 61.79; only phase 2 streamed: 15.8, 29.5 and 68.6 ms (two runs each).
*   **Not claimed:** other machines; the inverse transform; AArch64.

B66: phase 2's twiddle factors with AVX2 (D113)
------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** the scratch example of B65 (not kept) on 1 and 4 threads: `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward with `Scale::Length`, both buffers 16 bytes past a 64-byte line (`@16`) and on a line (`@64`); from 2^21 also `RealFft::new(n).with_threads(t)` `process_fwd`; median of 21 calls; built before (`main` at 024d143) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | N | threads | complex @16 before | after | ratio | complex @64 before | after | ratio | real fwd before | after | ratio |
    |--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 1 | 4.97 | 4.24 | 0.85 | 5.17 | 4.40 | 0.85 | | | |
    | 2^19 | 4 | 2.54 | 2.47 | 0.97 | 2.32 | 2.18 | 0.94 | | | |
    | 2^20 | 1 | 12.38 | 11.47 | 0.93 | 12.49 | 11.22 | 0.90 | | | |
    | 2^20 | 4 | 3.76 | 3.14 | 0.84 | 3.16 | 3.10 | 0.98 | | | |
    | 2^21 | 1 | 23.54 | 20.57 | 0.87 | 22.70 | 20.49 | 0.90 | 15.70 | 14.44 | 0.92 |
    | 2^21 | 4 | 8.78 | 8.59 | 0.98 | 8.82 | 8.53 | 0.97 | 5.86 | 5.67 | 0.97 |
    | 2^22 | 1 | 50.61 | 44.83 | 0.89 | 49.98 | 44.13 | 0.88 | 29.74 | 27.42 | 0.92 |
    | 2^22 | 4 | 17.90 | 17.68 | 0.99 | 17.97 | 17.55 | 0.98 | 14.17 | 14.03 | 0.99 |

    Ratios within 0.95 to 1.05 are noise (B65).
*   **Also seen** (the same example, the scalar changes only, without AVX2; three runs): one thread 0.94x to 0.99x, 4 threads 0.92x to 1.01x.
*   **Not claimed:** other machines; 12 and 24 threads; the inverse transform.

B67: phase 1's gather with software prefetch or an AVX2 copy (D114, rejected)
-----------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** the scratch example of B66 (not kept) on 1 and 4 threads: `ComplexFft::new(n).with_threads_from(t, 0)` `process` forward with `Scale::Length`, both buffers 16 bytes past a 64-byte line (`@16`) and on a line (`@64`); from 2^21 also `RealFft::new(n).with_threads(t)` `process_fwd`; median of 21 calls; `main` at 566d1ab and each variant built and run alternately, three runs each. Neither variant is kept.
*   **Result** (ratio variant / `main`, mean of the three runs; complex @16, complex @64, real forward):

    | N | threads | prefetch next strip | AVX2 copy |
    |--:|--:|--|--|
    | 2^19 | 1 | 1.06, 1.05 | 1.03, 1.04 |
    | 2^19 | 4 | 1.05, 0.88 | 1.04, 1.09 |
    | 2^20 | 1 | 1.09, 1.08 | 1.02, 1.02 |
    | 2^20 | 4 | 1.12, 1.14 | 1.03, 1.06 |
    | 2^21 | 1 | 1.01, 1.00, 1.06 | 1.04, 1.00, 1.01 |
    | 2^21 | 4 | 0.90, 0.89, 1.03 | 1.04, 1.05, 1.02 |
    | 2^22 | 1 | 1.09, 1.03, 1.01 | 1.01, 1.01, 0.99 |
    | 2^22 | 4 | 1.01, 1.01, 0.93 | 0.99, 1.02, 1.03 |

    `main` took 11.0 to 11.3 ms at 2^20 on one thread (@16). Ratios within 0.95 to 1.05 are noise (B65).
*   **Not claimed:** other machines; 12 and 24 threads.

B68: otfft-rs, the C++ OTFFT and FFTW on 1 to 24 threads after D111 to D113
---------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at 081f7b5 (D113). C++ OTFFT `v11.6.0-rc3` (`libotfft_c.so`, the release's Linux build, backend `AUTO`), FFTW `fftw-3.3.10-sse2-avx` with `libfftw3_threads`.
*   **Command:** the scratch example of B63 (not kept): `otfft_bench_core::run::measure_scoped` for one thread and `thread_rows` / `real_thread_rows` with both libraries loaded for 4, 12 and 24 threads, 50 ms samples, 7 samples each; forward (`fwd0`, FFTW r2c for the real transform), results checked against RustFFT and `realfft`; two runs. None wrong; 5 of 168 rows flagged noisy (UI-5).
*   **Result** (mean of the two medians, ms; the ratios are otfft-rs / the other library; the last column is B63's otfft-rs / C++):

    Complex transform:

    | N | threads | otfft-rs | C++ OTFFT | FFTW | / C++ | / FFTW | / C++ in B63 |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^19 | 1 | 5.40 | 5.65 | 5.29 | 0.96 | 1.02 | 1.14 |
    | 2^19 | 4 | 2.45 | 1.61 | 2.29 | 1.52 | 1.07 | 1.55 |
    | 2^19 | 12 | 1.66 | 1.35 | 1.14 | 1.23 | 1.46 | 1.18 |
    | 2^19 | 24 | 1.60 | 1.40 | 1.03 | 1.14 | 1.55 | 1.27 |
    | 2^20 | 1 | 15.04 | 9.77 | 11.90 | 1.54 | 1.26 | 1.76 |
    | 2^20 | 4 | 3.19 | 3.17 | 3.87 | 1.01 | 0.82 | 1.50 |
    | 2^20 | 12 | 2.51 | 1.97 | 3.19 | 1.27 | 0.79 | 1.19 |
    | 2^20 | 24 | 2.25 | 1.94 | 2.86 | 1.16 | 0.78 | 1.21 |
    | 2^21 | 1 | 21.18 | 19.08 | 26.10 | 1.11 | 0.81 | 1.63 |
    | 2^21 | 4 | 8.52 | 7.21 | 8.51 | 1.18 | 1.00 | 1.69 |
    | 2^21 | 12 | 6.38 | 5.85 | 7.72 | 1.09 | 0.83 | 1.41 |
    | 2^21 | 24 | 6.01 | 5.39 | 7.73 | 1.11 | 0.78 | 1.56 |
    | 2^22 | 1 | 46.52 | 39.50 | 53.41 | 1.18 | 0.87 | 1.84 |
    | 2^22 | 4 | 21.36 | 17.04 | 20.92 | 1.25 | 1.02 | 2.09 |
    | 2^22 | 12 | 12.07 | 11.48 | 20.88 | 1.05 | 0.58 | 1.97 |
    | 2^22 | 24 | 12.14 | 10.76 | 20.50 | 1.13 | 0.59 | 2.03 |

    Real transform (otfft-rs and the C++ OTFFT write N bins, FFTW N/2 + 1, RFFT-1):

    | N | threads | otfft-rs | C++ OTFFT | FFTW | / C++ | / FFTW | / C++ in B63 |
    |--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^20 | 1 | 6.46 | 5.05 | 4.23 | 1.28 | 1.53 | 1.51 |
    | 2^20 | 4 | 2.51 | 2.09 | 2.42 | 1.20 | 1.04 | 1.16 |
    | 2^20 | 12 | 1.86 | 1.77 | 2.06 | 1.05 | 0.90 | 1.06 |
    | 2^20 | 24 | 1.97 | 1.66 | 2.00 | 1.19 | 0.98 | 1.25 |
    | 2^21 | 1 | 14.69 | 12.31 | 10.18 | 1.19 | 1.44 | 1.52 |
    | 2^21 | 4 | 5.60 | 5.38 | 6.58 | 1.04 | 0.85 | 1.24 |
    | 2^21 | 12 | 4.23 | 3.81 | 5.83 | 1.11 | 0.73 | 1.04 |
    | 2^21 | 24 | 5.03 | 4.26 | 5.53 | 1.18 | 0.91 | 1.22 |
    | 2^22 | 1 | 26.96 | 25.44 | 23.63 | 1.06 | 1.14 | 1.45 |
    | 2^22 | 4 | 14.36 | 12.12 | 12.56 | 1.18 | 1.14 | 1.44 |
    | 2^22 | 12 | 11.33 | 10.40 | 13.15 | 1.09 | 0.86 | 1.35 |
    | 2^22 | 24 | 11.80 | 10.24 | 12.81 | 1.15 | 0.92 | 1.42 |

*   **Seen:** at 2^21 and 2^22 otfft-rs takes 1.04x to 1.25x of the C++ OTFFT's time on every thread count (B63: 1.41x to 2.09x for the complex transform). At 2^19 on one thread it takes 0.96x. Against FFTW the complex transform takes 0.58x to 0.83x from 2^20 on 12 and 24 threads. Largest gaps left: 2^19 on 4 threads, 1.52x (B63: 1.55x), and 2^20 on one thread, 1.54x.
*   **Runs differ:** by up to about 10% in most cells, but the complex transform of otfft-rs at 2^20 on one thread took 16.73 and 13.35 ms, and on 12 threads 3.24 and 1.78 ms; at 2^19 on 4 threads FFTW took 2.91 and 1.66 ms. The direct timing of B66 gave 11.2 to 11.5 ms for the complex transform at 2^20 on one thread; the bench's buffers and calls differ from it, not examined.
*   **Not claimed:** other machines; the inverse transform.

B69: 2^19 on threads in strips of 16 (D115)
-------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept): `ComplexFft::new(2^19).with_threads_from(t, 0)` `process` forward with `Scale::Length` on 1 to 24 threads, and `RealFft::new(2^20).with_threads(t)` `process_fwd` on 2 to 24 threads; five calls to warm up, then the median of 31 calls; built before (`main` at cc558da) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, ms; the ratio is after / before):

    | Transform | threads | before | after | ratio |
    |--|--:|--:|--:|--:|
    | complex 2^19 | 1 | 4.30 | 4.24 | 0.99 |
    | complex 2^19 | 2 | 4.02 | 2.86 | 0.71 |
    | complex 2^19 | 3 | 3.09 | 2.33 | 0.75 |
    | complex 2^19 | 4 | 2.46 | 2.02 | 0.82 |
    | complex 2^19 | 8 | 1.87 | 1.67 | 0.89 |
    | complex 2^19 | 12 | 1.60 | 1.52 | 0.94 |
    | complex 2^19 | 24 | 1.79 | 1.68 | 0.94 |
    | real 2^20 | 2 | 4.53 | 3.52 | 0.78 |
    | real 2^20 | 4 | 2.63 | 2.31 | 0.88 |
    | real 2^20 | 12 | 2.03 | 1.90 | 0.94 |
    | real 2^20 | 24 | 2.06 | 2.10 | 1.02 |

    The three runs of one build differ by up to about 8% on 8 to 24 threads and 4% elsewhere, so 0.94x to 1.02x is noise.
*   **Not claimed:** other machines; the inverse transform; other lengths.

B70: otfft-rs against the C++ OTFFT over the goal's range (D116): 2^4 to 2^22, both directions
----------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at 41cead9. C++ OTFFT `v11.6.0-rc3` (`libotfft_c.so`, the release's Linux build, backend `AUTO`).
*   **Command:** a scratch example (not kept) with `otfft_bench_measure::measure_samples` (7 samples of at least 10 ms, the input refilled every 64 calls, as the app): complex `ComplexFft::new(n).with_threads(t)` `process` with `Scale::None` against the C++ `fwd0` and `inv`; real `RealFft::new(n).with_threads(t)` `process_fwd` / `process_inv` with `Scale::None` against the C++ `fwd0` / `inv` (`bench-core`'s loader, which has `inv` since this entry); both libraries timed one after the other for each cell; 2^4 to 2^22 on one thread, 2^16 to 2^22 also on 4, 12 and 24 threads (`with_threads` and the C++ `create_threads` choose their own algorithm for the count); two runs.
*   **Result** (otfft-rs time / C++ time, mean of the two runs; `*`: the runs differ by more than 0.1):

    One thread:

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.94* | 0.98 | 2.01 | 2.05 | 1.34 | 1.62 | 1.46 | 1.51 | 0.97 | 1.41 | 1.36 | 1.52* | 1.20 | 1.14 | 0.60 | 0.93 | 1.08* | 1.08 | 1.07 |
    | complex inv | 0.81 | 0.93 | 2.10 | 2.00 | 1.31 | 1.57 | 1.42 | 1.46 | 0.95 | 1.34 | 1.40 | 1.42 | 1.17 | 1.13 | 0.76 | 1.20 | 1.09 | 1.06 | 1.04 |
    | real fwd | 1.64 | 1.72 | 1.49 | 2.04 | 1.81 | 1.51 | 1.72 | 1.49 | 1.48 | 1.07 | 1.41 | 1.20 | 1.30 | 1.10 | 1.06 | 0.69* | 1.32* | 1.25 | 1.09 |
    | real inv | 2.62 | 1.91 | 1.67 | 2.20 | 1.85 | 1.37 | 1.55 | 1.35 | 1.28 | 1.07 | 1.25 | 1.19 | 1.27 | 1.06 | 1.02 | 0.89* | 0.96 | 1.48 | 0.97 |

    Threads:

    | transform | threads | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 4 | 1.23 | 1.37 | 2.03* | 1.24 | 1.10* | 1.12* | 1.09* |
    | complex fwd | 12 | 1.71* | 1.49* | 2.80* | 1.18* | 0.97 | 1.12* | 1.05 |
    | complex fwd | 24 | 0.85* | 0.78* | 1.55* | 1.31* | 0.96 | 1.20 | 1.16* |
    | complex inv | 4 | 1.23 | 1.37 | 2.05 | 1.61 | 1.54* | 1.46* | 1.08 |
    | complex inv | 12 | 1.76* | 1.58* | 3.10* | 1.11 | 1.24* | 1.07 | 1.00 |
    | complex inv | 24 | 1.63* | 0.79* | 2.87* | 0.79* | 0.71* | 1.00* | 1.11 |
    | real fwd | 4 | 1.26 | 1.17 | 1.19 | 1.65 | 1.17* | 1.21 | 0.99 |
    | real fwd | 12 | 1.28 | 1.15 | 1.22 | 2.15 | 1.09 | 1.33* | 1.15 |
    | real fwd | 24 | 1.27 | 1.21 | 1.31 | 1.97* | 1.11 | 1.28* | 1.21* |
    | real inv | 4 | 1.22 | 1.13 | 1.12 | 1.23 | 1.27* | 1.03* | 0.89 |
    | real inv | 12 | 1.23 | 1.12* | 1.14 | 1.42* | 0.99 | 1.10 | 0.92 |
    | real inv | 24 | 1.23 | 1.15* | 1.24 | 1.35 | 0.18 | 0.79* | 0.95 |

*   **Seen:** below 1 at 2^4 and 2^5 (complex), 2^12 and 2^18 (0.60x / 0.76x) on one thread. Largest gaps: threads below 2^19, where otfft-rs stays on one thread (`THREADS_MIN_LEN`) and the C++ library does not (complex 2^18: 2.03x to 3.10x; the real FFT at 2^19, whose half plan is 2^18: 1.65x to 2.15x forward); one thread at 2^6 and 2^7 (2.0x to 2.1x complex) and 2^8 to 2^17 (1.13x to 1.62x); the real FFT on one thread from 2^4 to 2^12 (1.28x to 2.62x). From 2^20 most cells lie between 0.9x and 1.2x.
*   **Odd:** the C++ real inverse at 2^20 on 24 threads took 15.1 ms against 2.2 ms on 12 threads, in both runs; its ratio (0.18) is left out of the conclusions.
*   **Not claimed:** other machines; AArch64; the scaled functions (`fwd`, `invn`, unitary).

B71: threads below 2^19 where they pay (D117)
---------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile.
*   **Command:** a scratch example (not kept) with `otfft_bench_measure::measure_samples` (7 samples of at least 10 ms, the input refilled every 64 calls): `ComplexFft::new(n).with_threads(t)` `process` forward, `Scale::None`, at 2^16 to 2^18, and `RealFft::new(n).with_threads(t)` `process_fwd` at 2^17 to 2^19, on 1 to 24 threads; built before (`main` at b2f765e) and after and run alternately, three runs each.
*   **Result** (mean of the three runs, µs before -> after, ratio after / before; counts below `min_threads` stay on one thread in both builds):

    | Transform | 1 | 2 | 3 | 4 | 6 | 8 | 12 | 24 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex 2^16 | 217 -> 221 (1.02) | 221 -> 229 (1.04) | 222 -> 228 (1.03) | 231 -> 229 (0.99) | 235 -> 177 (0.76) | 246 -> 168 (0.68) | 230 -> 162 (0.71) | 234 -> 183 (0.78) |
    | complex 2^17 | 552 -> 547 (0.99) | 601 -> 575 (0.96) | 596 -> 600 (1.01) | 588 -> 575 (0.98) | 586 -> 499 (0.85) | 599 -> 449 (0.75) | 583 -> 438 (0.75) | 582 -> 523 (0.90) |
    | complex 2^18 | 1158 -> 1187 (1.03) | 1275 -> 1248 (0.98) | 1274 -> 1093 (0.86) | 1275 -> 879 (0.69) | 1230 -> 657 (0.53) | 1266 -> 647 (0.51) | 1268 -> 534 (0.42) | 1274 -> 576 (0.45) |
    | real 2^17 | 294 -> 301 (1.02) | 288 -> 293 (1.02) | 293 -> 300 (1.02) | 294 -> 292 (0.99) | 301 -> 280 (0.93) | 301 -> 288 (0.96) | 299 -> 281 (0.94) | 297 -> 330 (1.11) |
    | real 2^18 | 696 -> 719 (1.03) | 696 -> 715 (1.03) | 681 -> 709 (1.04) | 707 -> 720 (1.02) | 698 -> 538 (0.77) | 687 -> 557 (0.81) | 691 -> 514 (0.74) | 678 -> 570 (0.84) |
    | real 2^19 | 1694 -> 1721 (1.02) | 1713 -> 1706 (1.00) | 1726 -> 1446 (0.84) | 1752 -> 1259 (0.72) | 1762 -> 1063 (0.60) | 1693 -> 1042 (0.62) | 1678 -> 1015 (0.61) | 1686 -> 1080 (0.64) |

    The plain-plan cells (unchanged code) differ by 0.96x to 1.04x between the builds, which is the noise of these runs. The real 2^17 row is the rule of D117 alone; D118 keeps 2^17 on one thread, as before.
*   **Also seen** (the probe before the rule, the two-phase transform forced with `with_threads_from(t, 0)`, ratio to the plain plan): 2^12 2.39x to 5.84x, 2^13 2.21x to 3.18x, 2^14 1.33x to 2.33x, 2^15 1.22x to 2.08x on 1 to 24 threads.
*   **Not claimed:** other machines; the inverse transform; the comparison with the C++ library (B70 is before this change).

B72: AVX2 radix-8 first stage, its table, twiddle-free last stages, `Dif8` at 2^6 and 2^9 (D119)
-------------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** a scratch example (not kept) with `otfft_bench_measure::measure_samples` (7 samples of at least 10 ms, the input refilled every 64 calls) on one thread: `ComplexFft::new(n)` `process`, `Scale::None`, at 2^4 to 2^11, and `RealFft::new(n)` `process_fwd` / `process_inv` at 2^5 to 2^12, forward and inverse, against the C++ library's `fwd0` / `inv`; built before (`main` at 2b67af1) and after and run alternately, three rounds.
*   **Result** (mean of the three rounds, ns before -> after, ratio after / before; the C++ time; the ratio to the C++ time before -> after):

    | | fwd: otfft-rs | C++ | vs C++ | inv: otfft-rs | C++ | vs C++ |
    |--|--|--:|--|--|--:|--|
    | complex 2^4 | 14 -> 14 (0.99) | 18 | 0.78 -> 0.77 | 14 -> 14 (1.01) | 19 | 0.75 -> 0.75 |
    | complex 2^5 | 35 -> 36 (1.02) | 33 | 1.07 -> 1.10 | 35 -> 37 (1.04) | 35 | 1.00 -> 1.04 |
    | complex 2^6 | 117 -> 78 (0.66) | 60 | 1.96 -> 1.30 | 118 -> 78 (0.66) | 62 | 1.90 -> 1.26 |
    | complex 2^7 | 254 -> 234 (0.92) | 128 | 1.99 -> 1.83 | 266 -> 241 (0.91) | 143 | 1.85 -> 1.68 |
    | complex 2^8 | 393 -> 383 (0.97) | 312 | 1.26 -> 1.23 | 405 -> 387 (0.96) | 329 | 1.23 -> 1.18 |
    | complex 2^9 | 1076 -> 955 (0.89) | 663 | 1.62 -> 1.44 | 1084 -> 984 (0.91) | 695 | 1.56 -> 1.42 |
    | complex 2^10 | 1927 -> 2001 (1.04) | 1566 | 1.23 -> 1.28 | 1967 -> 2042 (1.04) | 1630 | 1.21 -> 1.25 |
    | complex 2^11 | 4635 -> 5525 (1.19) | 3503 | 1.32 -> 1.58 | 4686 -> 5591 (1.19) | 3623 | 1.29 -> 1.54 |
    | real 2^5 | 58 -> 60 (1.04) | 34 | 1.71 -> 1.77 | 91 -> 84 (0.93) | 42 | 2.18 -> 2.03 |
    | real 2^6 | 106 -> 119 (1.12) | 65 | 1.63 -> 1.83 | 123 -> 134 (1.09) | 73 | 1.69 -> 1.84 |
    | real 2^7 | 236 -> 180 (0.76) | 102 | 2.32 -> 1.77 | 266 -> 195 (0.74) | 114 | 2.33 -> 1.71 |
    | real 2^8 | 426 -> 436 (1.02) | 229 | 1.86 -> 1.90 | 424 -> 421 (0.99) | 238 | 1.78 -> 1.77 |
    | real 2^9 | 741 -> 734 (0.99) | 477 | 1.55 -> 1.54 | 747 -> 741 (0.99) | 542 | 1.38 -> 1.37 |
    | real 2^10 | 1700 -> 1608 (0.95) | 968 | 1.75 -> 1.66 | 1725 -> 1623 (0.94) | 1107 | 1.56 -> 1.47 |
    | real 2^11 | 3157 -> 3358 (1.06) | 2260 | 1.40 -> 1.49 | 3176 -> 3480 (1.10) | 2588 | 1.23 -> 1.34 |
    | real 2^12 | 7229 -> 7501 (1.04) | 4764 | 1.52 -> 1.57 | 7401 -> 7617 (1.03) | 5434 | 1.36 -> 1.40 |

    The lengths whose code did not change (complex 2^4, 2^5, 2^8, 2^10, 2^11; real 2^5, 2^6, 2^8, 2^9, 2^11, 2^12) differ by 0.93x to 1.19x between the builds, the same in all three rounds (complex 2^11 1.15x to 1.25x). Run in a plain loop (`perf stat`, the default plan at 2^10 and 2^11, `Scale::Length`), both builds take the same cycles and instructions within 0.5%, so these differences come from where the code and the buffers land in each build, not from the change.
*   **Also seen** (a scratch run before the default changed, ns forward): `Dif8` at 2^6 165 (`main`) -> 107 (last stages) -> 83 to 88 (first stage) -> 74 to 77 (table); with the twiddle factors hoisted out of the loops (wrong results, an upper bound) the default plan at 2^6 took 105 ns before and after, `Dif8` 92.
*   **Not claimed:** other machines; SSE2, NEON and scalar plans; threads.

B73: AVX2 radix-16 first stage with its table, radix-16 stages in two halves, `Dif16` at 2^7 (D120)
---------------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** the scratch example of B72 (not kept): one thread, `ComplexFft::new(n)` `process`, `Scale::None`, at 2^4 to 2^11, and `RealFft::new(n)` `process_fwd` / `process_inv` at 2^5 to 2^12, forward and inverse, against the C++ library's `fwd0` / `inv`; built before (`main` at b6c29e4) and after and run alternately, three rounds.
*   **Result** (mean of the three rounds, ns before -> after, ratio after / before; the C++ time; the ratio to the C++ time before -> after):

    | | fwd: otfft-rs | C++ | vs C++ | inv: otfft-rs | C++ | vs C++ |
    |--|--|--:|--|--|--:|--|
    | complex 2^4 | 14 -> 14 (1.02) | 18 | 0.79 -> 0.80 | 15 -> 15 (1.01) | 19 | 0.77 -> 0.78 |
    | complex 2^5 | 31 -> 45 (1.46) | 33 | 0.94 -> 1.37 | 32 -> 38 (1.20) | 35 | 0.90 -> 1.08 |
    | complex 2^6 | 79 -> 83 (1.05) | 60 | 1.33 -> 1.39 | 79 -> 85 (1.08) | 62 | 1.26 -> 1.36 |
    | complex 2^7 | 237 -> 185 (0.78) | 129 | 1.84 -> 1.44 | 242 -> 186 (0.77) | 138 | 1.75 -> 1.34 |
    | complex 2^8 | 381 -> 383 (1.00) | 306 | 1.25 -> 1.25 | 383 -> 387 (1.01) | 327 | 1.17 -> 1.18 |
    | complex 2^9 | 936 -> 946 (1.01) | 656 | 1.43 -> 1.44 | 962 -> 970 (1.01) | 693 | 1.39 -> 1.40 |
    | complex 2^10 | 1974 -> 2161 (1.09) | 1546 | 1.28 -> 1.40 | 2014 -> 2186 (1.09) | 1610 | 1.25 -> 1.36 |
    | complex 2^11 | 5296 -> 4637 (0.88) | 3495 | 1.52 -> 1.33 | 5376 -> 4732 (0.88) | 3630 | 1.48 -> 1.30 |
    | real 2^5 | 58 -> 58 (0.99) | 34 | 1.71 -> 1.69 | 86 -> 85 (0.99) | 42 | 2.05 -> 2.03 |
    | real 2^6 | 121 -> 112 (0.93) | 65 | 1.85 -> 1.72 | 147 -> 130 (0.88) | 73 | 2.02 -> 1.78 |
    | real 2^7 | 183 -> 184 (1.01) | 103 | 1.77 -> 1.78 | 198 -> 208 (1.05) | 116 | 1.71 -> 1.79 |
    | real 2^8 | 439 -> 375 (0.85) | 226 | 1.94 -> 1.66 | 423 -> 363 (0.86) | 238 | 1.78 -> 1.52 |
    | real 2^9 | 728 -> 721 (0.99) | 476 | 1.53 -> 1.52 | 732 -> 745 (1.02) | 535 | 1.37 -> 1.39 |
    | real 2^10 | 1597 -> 1656 (1.04) | 974 | 1.64 -> 1.70 | 1595 -> 1580 (0.99) | 1134 | 1.41 -> 1.39 |
    | real 2^11 | 3288 -> 3316 (1.01) | 2212 | 1.49 -> 1.50 | 3442 -> 3447 (1.00) | 2590 | 1.33 -> 1.33 |
    | real 2^12 | 7284 -> 7387 (1.01) | 4749 | 1.53 -> 1.56 | 7440 -> 7468 (1.00) | 5436 | 1.37 -> 1.37 |

    The changed plans are the complex 2^7 and the real 2^8 (its half plan is 2^7). Of the others, complex 2^5 took 1.46x forward and 1.20x inverse in this binary, in all three rounds, and complex 2^10 1.09x, complex 2^11 0.88x. Run in a plain loop (`perf stat`, the default plan at 2^5 and 2^10, `Scale::Length`), both builds take the same instructions and cycles within 1%, so, as in B72, these differences come from where code and buffers land in each build.
*   **Also seen** (scratch runs, ns forward): `Dif16` at 2^7 645 (`main`) -> 227 to 235 (first stage with table) -> 186 to 197 (both stages in halves); at 2^8 about 600 -> 405 to 435, against 380 to 400 for `Dif4`; at 2^11 13 to 14 µs against 5 for `Dif4` (the middle stage).
*   **Not claimed:** other machines; SSE2, NEON and scalar plans; threads.

B74: the real inverse with a plain copy and no job slots on one thread (D121)
-----------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** the scratch example of B72 (not kept), its real rows: one thread, `RealFft::new(n)` `process_fwd` / `process_inv`, `Scale::None`, at 2^5 to 2^12, against the C++ library's `fwd0` / `inv`; built before (`main` at d15bb09) and after and run alternately, three rounds.
*   **Result** (mean of the three rounds, ns before -> after, ratio after / before; the C++ time; the ratio to the C++ time before -> after):

    | N | fwd: otfft-rs | C++ | vs C++ | inv: otfft-rs | C++ | vs C++ |
    |--:|--|--:|--|--|--:|--|
    | 2^5 | 57 -> 59 (1.04) | 34 | 1.70 -> 1.77 | 84 -> 45 (0.54) | 41 | 2.02 -> 1.08 |
    | 2^6 | 110 -> 108 (0.98) | 64 | 1.70 -> 1.67 | 129 -> 88 (0.69) | 72 | 1.79 -> 1.23 |
    | 2^7 | 181 -> 176 (0.98) | 102 | 1.77 -> 1.73 | 197 -> 141 (0.72) | 114 | 1.74 -> 1.24 |
    | 2^8 | 370 -> 370 (1.00) | 226 | 1.64 -> 1.64 | 358 -> 314 (0.88) | 238 | 1.51 -> 1.32 |
    | 2^9 | 717 -> 741 (1.03) | 472 | 1.52 -> 1.57 | 741 -> 670 (0.90) | 531 | 1.40 -> 1.26 |
    | 2^10 | 1592 -> 1593 (1.00) | 964 | 1.65 -> 1.65 | 1592 -> 1424 (0.89) | 1100 | 1.45 -> 1.29 |
    | 2^11 | 3294 -> 3287 (1.00) | 2211 | 1.49 -> 1.49 | 3421 -> 3232 (0.94) | 2524 | 1.36 -> 1.28 |
    | 2^12 | 7183 -> 7195 (1.00) | 4685 | 1.53 -> 1.54 | 7326 -> 6954 (0.95) | 5391 | 1.36 -> 1.29 |

    The forward code did not change; its cells differ by 0.98x to 1.04x between the builds.
*   **Also seen** (a scratch run before the change, ns forward, the half-length complex transform alone subtracted from the whole): the split and glue took 55, 75, 110, 194, 339 and 645 ns at 2^5 to 2^10, the C++ library's 17, 33, 42, 100, 170 and 315 ns; at 2^13 the C++ real FFT took 22 µs against 9 µs for its half transform, so that length was left out.
*   **Not claimed:** other machines; threads.

B75: the forward split of the real FFT with one product per pair (D122)
-----------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** the scratch example of B72 (not kept), its real rows: one thread, `RealFft::new(n)` `process_fwd` / `process_inv`, `Scale::None`, at 2^5 to 2^12, against the C++ library's `fwd0` / `inv`; built before (`main` at 24e057b) and after and run alternately, three rounds.
*   **Result** (mean of the three rounds, ns before -> after, ratio after / before; the C++ time; the ratio to the C++ time before -> after):

    | N | fwd: otfft-rs | C++ | vs C++ | inv: otfft-rs | C++ | vs C++ |
    |--:|--|--:|--|--|--:|--|
    | 2^5 | 64 -> 47 (0.73) | 34 | 1.85 -> 1.35 | 45 -> 45 (1.01) | 42 | 1.07 -> 1.08 |
    | 2^6 | 108 -> 101 (0.93) | 66 | 1.64 -> 1.54 | 93 -> 84 (0.91) | 74 | 1.26 -> 1.14 |
    | 2^7 | 180 -> 152 (0.85) | 103 | 1.73 -> 1.47 | 141 -> 144 (1.02) | 115 | 1.22 -> 1.25 |
    | 2^8 | 369 -> 323 (0.87) | 229 | 1.61 -> 1.41 | 312 -> 320 (1.03) | 241 | 1.29 -> 1.33 |
    | 2^9 | 726 -> 657 (0.90) | 476 | 1.52 -> 1.38 | 666 -> 685 (1.03) | 534 | 1.25 -> 1.28 |
    | 2^10 | 1578 -> 1469 (0.93) | 964 | 1.64 -> 1.52 | 1415 -> 1486 (1.05) | 1115 | 1.27 -> 1.33 |
    | 2^11 | 3291 -> 3066 (0.93) | 2243 | 1.47 -> 1.37 | 3226 -> 3314 (1.03) | 2584 | 1.25 -> 1.28 |
    | 2^12 | 7270 -> 6889 (0.95) | 4778 | 1.52 -> 1.44 | 7109 -> 7076 (1.00) | 5550 | 1.28 -> 1.27 |

    The inverse code did not change; its cells differ by 0.91x to 1.05x between the builds. In a plain loop of `inv` (scratch, not kept) under `perf stat -e cycles,instructions`, both builds took the same cycles and instructions within 0.7% at 2^10 and 2^11, so those differences come from where code and buffers land in each binary (as in B72 and B73).
*   **Not claimed:** other machines; threads.

B76: the AVX2 middle radix-8 stage in the C++ OTFFT's loop order (D123)
-----------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** the scratch example of B72 (not kept): one thread, `ComplexFft::new(n)` `process` at 2^4 to 2^11 and `RealFft::new(n)` `process_fwd` / `process_inv` at 2^5 to 2^12, `Scale::None`, against the C++ library's `fwd0` / `inv`; built before (`main` at b8ff81e) and after and run alternately, three rounds.
*   **Result** where the new stage runs (mean of the three rounds, ns before -> after, ratio after / before; the ratio to the C++ time before -> after):

    | | before -> after | vs C++ |
    |--|--|--|
    | complex fwd 2^9 | 945 -> 857 (0.91) | 1.45 -> 1.31 |
    | complex inv 2^9 | 970 -> 869 (0.90) | 1.40 -> 1.26 |
    | real fwd 2^10 | 1412 -> 1344 (0.95) | 1.46 -> 1.39 |
    | real inv 2^10 | 1435 -> 1340 (0.93) | 1.26 -> 1.18 |

    The other default plans do not run the stage; their cells differ by 0.88x to 1.12x between the builds (real 2^6 to 2^9 1.05x to 1.12x in all rounds). In a plain loop (scratch, not kept) under `perf stat -e cycles,instructions`, both builds took the same instructions within 0.05% and cycles within 4% for the real plans of 64, 256 and 512, so those differences come from where code and buffers land in each binary (as in B72, B73 and B75).
*   **Also measured** (a hot loop of one plan, scratch, ns per forward call): `Dif8` against `Dif4` after the change: 2^8 410 / 380, 2^9 850 / 1060, 2^10 2240 to 2310 / 2220 to 2260, 2^11 6150 / 5200, 2^12 14600 / 9500, 2^14 89000 / 51000.
*   **Not claimed:** other machines; threads.

B77: the work space of `process` off the data's 4 KB grid (D124)
---------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** a scratch example (not kept) with `otfft_bench_measure::measure_samples`: one thread, `ComplexFft::new(n)` and `ComplexFft::with_kernel(n, k)` `process` with a scratch buffer of `scratch_len()` values, `Scale::None`, at 2^10 to 2^17, against the C++ library's `fwd0` / `inv`; built before (`main` at 935bc05) and after and run alternately, two rounds.
*   **Result** forward (mean of the two rounds, µs before -> after, ratio after / before; the C++ time):

    | N | C++ | default | `Dif4` | `Dif8` | `Dif16` | `Dit8` |
    |--:|--:|--|--|--|--|--|
    | 2^10 | 1.6 | 2.1 -> 2.2 (1.03) | 2.1 -> 2.2 (1.04) | 2.2 -> 2.2 (1.03) | 2.8 -> 2.8 (0.98) | 2.4 -> 2.4 (1.00) |
    | 2^11 | 3.4 | 5.1 -> 4.6 (0.90) | 5.1 -> 4.6 (0.90) | 5.1 -> 4.2 (0.82) | 12.5 -> 5.9 (0.47) | 6.7 -> 6.0 (0.89) |
    | 2^12 | 8.9 | 9.3 -> 8.6 (0.92) | 9.3 -> 8.7 (0.93) | 12.2 -> 8.9 (0.73) | 54.2 -> 20.4 (0.38) | 26.6 -> 13.4 (0.50) |
    | 2^13 | 17.2 | 23.8 -> 24.0 (1.01) | 23.8 -> 23.9 (1.00) | 32.2 -> 25.0 (0.78) | 51.8 -> 48.7 (0.94) | 37.6 -> 29.0 (0.77) |
    | 2^14 | 37.4 | 53.8 -> 44.5 (0.83) | 53.9 -> 45.0 (0.84) | 70.1 -> 48.2 (0.69) | 96.0 -> 84.9 (0.88) | 96.1 -> 59.1 (0.61) |
    | 2^15 | 80.8 | 115.4 -> 105.2 (0.91) | 110.9 -> 100.5 (0.91) | 255.3 -> 106.1 (0.42) | 230.3 -> 178.6 (0.78) | 304.9 -> 131.2 (0.43) |
    | 2^16 | 187.7 | 228.0 -> 196.2 (0.86) | 233.5 -> 203.0 (0.87) | 507.1 -> 231.6 (0.46) | 859.3 -> 437.6 (0.51) | 568.3 -> 303.3 (0.53) |
    | 2^17 | 495.9 | 554.2 -> 509.8 (0.92) | 563.6 -> 511.9 (0.91) | 1035.8 -> 500.6 (0.48) | 1119.0 -> 1012.8 (0.91) | 1102.5 -> 587.1 (0.53) |

    Inverse: the default plan 0.86x to 0.93x from 2^11 to 2^17 (1.02x at 2^10), `Dif8` 0.40x to 0.81x from 2^11.
*   **The 2^10 row** was measured with the extra values (the first version started them at 1024); it shows no gain, so they start at 2048.
*   **Also seen** (scratch probes with timers around each stage, not kept): the `Dif8` stage with stride 512 at 2^14 took 28.3 µs with the work space on the data's 4 KB grid and 10.0 µs moved by 512 bytes, the last stage at 2^15 (stride 4096) 38 and 13 µs; a move by 64 bytes made the last stage at 2^15 102 µs in one run. `Dif4` per stage did not change with the move in that probe.
*   **Not claimed:** other machines; threads; the real FFT (its half plan does not get the placement).

B78: a padded work space for the real FFT's half plan, and `Dif8` as the default at 2^11 and 2^17 (D125, rejected)
------------------------------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile. C++ OTFFT v11.6.0-rc3 (`libotfft_c.so`, `OTFFT_C_LIBRARY`).
*   **Command:** scratch examples (not kept) with `otfft_bench_measure::measure_samples` (7 samples of 10 ms), one thread, `Scale::None`, against the C++ library's `fwd0` / `inv`, on `main` at 75ce9b4. (1) `RealFft::new(n)` `process_fwd` / `process_inv` at 2^11 to 2^19, the half plan in the output's upper half and in a padded thread-local buffer (switched by an environment variable in one build), two rounds. (2) `ComplexFft::new(n)` at 2^10 to 2^21 and `RealFft::new(n)` at 2^12 and 2^18, with `Dif4` (before) and `Dif8` (after) as the default at 2^11 and 2^17, built alternately, three rounds.
*   **Result** (1), µs, output half -> padded buffer: forward 2^11 3.0 -> 2.8 (0.95), 2^12 6.5 -> 6.4, 2^13 12.3 -> 12.2, 2^14 31.2 -> 31.0, 2^15 64.5 -> 65.5, 2^16 133.4 -> 136.8 (1.03), 2^17 274.2 -> 271.8, 2^18 649.9 -> 662.3, 2^19 1543 -> 1896 (1.23); inverse 0.96x to 1.04x from 2^11 to 2^18, 2^19 1871 -> 2220 (1.19).
*   **Result** (2), µs, mean of the three rounds, `Dif4` -> `Dif8` default:

    | | forward | inverse |
    |--|--|--|
    | complex 2^11 | 4.7 -> 4.3 (0.92) | 4.7 -> 4.3 (0.91) |
    | complex 2^17 | 503.8 -> 523.0 (1.04) | 525.0 -> 535.2 (1.02) |
    | complex 2^20 (tiles of 2^11) | 10908 -> 12772 (1.17) | 11052 -> 12319 (1.11) |
    | complex 2^21 (tiles of 2^11) | 20686 -> 21978 (1.06) | 20781 -> 22661 (1.09) |
    | real 2^12 (half plan 2^11) | 6.8 -> 8.9 (1.30) | 7.3 -> 6.5 (0.89) |
    | real 2^18 (half plan 2^17) | 651.6 -> 1117.1 (1.71) | 714.3 -> 1170.7 (1.64) |

    The lengths whose plans did not change moved by 0.99x to 1.08x between the builds.
*   **Also seen:** with one thread, the real FFT is within 1.00x to 1.06x of the C++ time at 2^17 and 2^18, and faster at 2^13 and 2^19 (0.59x to 0.84x); the C++ complex transform took 2.19 ms forward at 2^18 against 1.12 ms for ours.
*   **Not claimed:** other machines; threads.

B79: C++ OTFFT rc4, AVX-512 against AVX2, and otfft-rs against both, on a Core i7-1165G7 (D126, #132)
-----------------------------------------------------------------------------------------------------
*   **Machine:** Intel Core i7-1165G7 (Tiger Lake-U, 4 cores, 8 logical CPUs, AVX2, FMA, AVX-512 F/DQ/BW/VL/CD/VNNI), 15.7 GiB, Windows 11 Pro 10.0.26300, notebook on AC power, power mode *Best performance* (overlay `ded574b5-…`, read before every run), VS Code and Firefox open, background load not controlled.
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at e247b81. C++ OTFFT `v11.6.0-rc4` release artefact `otfft_c-windows-x86_64.dll` (MSVC 19.52.37032.0), fetched with `otfft-bench-cli fetch-cpp --prerelease` and checked against the manifest's SHA-256.
*   **Command:** (1) `otfft-bench-cli run --preset profile --cpp-lib otfft_c.dll --cpp-backend avx2|avx512 --out FILE`, three rounds of an AVX2 run then an AVX-512 run (17:45 to 18:52; 8.6 to 12.5 minutes a run). (2) A scratch example (not kept): both backends loaded in one process (`Cpp::with_backend`), each case timed with `otfft_bench_measure::measure_samples` (5 samples of 20 ms) for AVX2 and AVX-512 right after each other, the order swapped every round, seven rounds; complex and real `fwd0`, 2^10 to 2^22 on one thread (pinned, raised priority), and 4 threads (complex from 2^16, real from 2^18). All 8,682 profile rows (1,447 a run) and all 266 rows of (2) were correct; every plan reported the backend it was asked for.
*   **Drift between runs:** (1) cannot compare the two backends across runs. In round 1 every library was slower in the AVX-512 run than in the AVX2 run, the unchanged Rust code too (otfft-rs median 1.25x, RustFFT 1.24x over the one-thread rows), and the runs got longer from round to round (8.6 to 12.5 minutes); heat of the notebook is the likely cause. So the backends are compared by (2) only, and (1) gives otfft-rs against C++ within each run.
*   **Result** (2), C++ AVX-512 time / AVX2 time, median of seven rounds (rounds below 1.0 in brackets where not all seven):

    | log2 N | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex, 1 thread | 0.91 (4) | 0.94 (6) | 0.84 | 0.95 (6) | 0.90 | 0.93 (6) | 0.98 (5) | 0.99 (4) | 0.82 | 0.82 | 0.78 | 0.74 | 0.72 |
    | complex, 4 threads | | | | | | | 1.03 (3) | 0.98 (5) | 0.96 | 0.94 (4) | 0.87 | 0.88 | 0.90 |
    | real, 1 thread | 0.76 (4) | 1.00 (4) | 0.95 (6) | 0.88 | 0.92 | 0.92 | 0.93 | 1.00 (3) | 0.95 (5) | 0.88 | 0.95 (6) | 0.94 | 0.71 |
    | real, 4 threads | | | | | | | | | 0.99 (4) | 0.97 (6) | 0.96 (6) | 0.88 | 0.91 (6) |

    The AVX-512 backend is faster or even everywhere, most at the largest complex lengths on one thread (0.72x to 0.82x from 2^18), less on 4 threads (0.87x to 0.90x from 2^20). The C++ project measured 0.70x to 0.84x at 2^20 and 2^22 on the same CPU model (C++ D93).
*   **Result** (1), otfft-rs (`ComplexFft::new` / `RealFft::new`, `Isa::detect()` = `avx2`) time / C++ time of the same run, one thread, median of three rounds:

    | log2 N | 6 | 8 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex, C++ AVX2 | 1.20 | 1.27 | 1.56 | 2.66 | 1.22 | 2.08 | 1.87 | 2.71 | 1.23 | 2.80 | 1.90 | 2.05 | 1.94 | 1.28 | 1.32 |
    | complex, C++ AVX-512 | 1.29 | 1.33 | 1.53 | 2.72 | 1.42 | 2.33 | 3.07 | 3.00 | 1.21 | 2.49 | 2.26 | 2.52 | 1.95 | 1.69 | 1.91 |
    | real, C++ AVX2 | 1.17 | 1.35 | 1.16 | 1.17 | 1.71 | 1.50 | 2.06 | 1.93 | 1.43 | 1.05 | 1.40 | 1.46 | 1.18 | 1.34 | 1.29 |
    | real, C++ AVX-512 | 0.77 | 1.33 | 1.30 | 1.13 | 1.97 | 1.67 | 2.30 | 1.48 | 1.59 | 1.06 | 1.36 | 1.40 | 1.33 | 1.39 | 1.43 |

    On threads, against C++ AVX2: complex 0.85x to 1.34x on 4 threads from 2^19, 1.09x to 1.60x on 8 threads from 2^19, 2.5x to 3.2x on 8 threads at 2^16 to 2^18; real 0.99x to 1.55x on 4 threads from 2^19.
*   **Why otfft-rs is further behind here than on the Ryzen (B70):** (the FMA figure below is corrected in B80 and B81: it compared `new`, a one-thread two-phase plan from 2^19, with the plain plan on `avx2fma`; FMA alone gives about 1.00x there) the profile times every class and instruction set, and the fastest otfft-rs row at every length from 2^6 was on `avx2fma`, which `detect()` does not choose (D24). The fastest row of any class takes, against C++ AVX2 on one thread, 0.90x to 1.67x (complex) and 0.80x to 1.55x (real) of the C++ time, where the default plan takes 1.20x to 2.80x and 1.05x to 2.06x. FMA alone, default class, gives 0.60x to 0.75x of the `avx2` time from 2^17 to 2^22 (complex, median of six runs), 0.86x to 1.00x below. The rest of the gap is the choice of class, whose built-in table was measured on the Ryzen 9 3900X: `Dif8` or `Dit8` was fastest from 2^11 to 2^19 at most lengths.
*   **Not claimed:** other machines; the inverse (the profile times the forward transform only); 2 and 8 threads in (2).


B80: B79's profiles read again for FMA (D128)
---------------------------------------------
*   **Data:** the six profile runs of B79 (Core i7-1165G7, rustc 1.100.0, `main` at e247b81), kept in `docs/benchmark-data/2026-12-19-i7-1165g7-b79/` with the scripts of B79. No new measurement.
*   **Command:** `python -I docs/benchmark-data/2026-12-19-i7-1165g7-b79/fma_reread.py docs/benchmark-data/2026-12-19-i7-1165g7-b79`.
*   **Why:** B79 found FMA "alone" at 0.60x to 0.75x of the `avx2` time from 2^17, but the profile's `avx2` default row is `ComplexFft::new(n)` and the `avx2fma` default row is `ComplexFft::with_isa(n, Avx2Fma)`: from 2^19 `new` is the one-thread two-phase transform and `with_isa` the plain plan. The class rows (`with_kernel_isa`) are the same plan on both sets.
*   **Result,** complex, one thread, median of the six runs (`new / Dif`: the `avx2` `new` row over the `avx2` row of its class, `Dif4` up to 2^19, `Dif8` above, smallest and largest of the six):

    | log2 N | 10 | 12 | 14 | 16 | 17 | 18 | 19 | 20 | 21 | 22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | B79's ratio (`with_isa` FMA / `new`) | 0.90 | 1.00 | 0.86 | 1.00 | 0.63 | 0.68 | 0.68 | 0.60 | 0.75 | 0.72 |
    | `Dif8` FMA / `Dif8` | 0.89 | 0.94 | 1.18 | 0.98 | 0.90 | 0.84 | 0.96 | 1.00 | 1.02 | 0.98 |
    | fastest class FMA / fastest class | 0.89 | 1.08 | 1.14 | 0.98 | 0.93 | 0.85 | 0.96 | 1.00 | 1.04 | 0.98 |
    | `new / Dif` (same plan up to 2^18) | 0.93..1.07 | 0.60..1.60 | 1.00..1.07 | 0.99..1.06 | 0.97..1.47 | 1.10..1.49 | 1.36..1.55 | 1.44..1.77 | 1.14..1.52 | 1.16..1.61 |

    The real transform (class rows only): FMA 0.85x to 1.01x.
*   **Reading:** from 2^19 B79's ratio is the one-thread two-phase transform losing against the plain plan, not FMA, which gives 0.96x to 1.04x there. Below 2^19 single rows of the profile are not reliable enough for a ratio: the same plan (`new` and `Dif4` up to 2^18) differed by up to 1.60x. B81 measures both questions in one process.


B81: FMA per class, and the one-thread two-phase transform, timed in one process on a Core i7-1165G7 (D128, D129)
-----------------------------------------------------------------------------------------------------------------
*   **Machine:** as B79 (Intel Core i7-1165G7, Windows 11 Pro 10.0.26300, notebook on AC power, power mode *Best performance*, overlay `ded574b5-…` read before the run, VS Code and Firefox open). rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at 3838669.
*   **Command:** the harness `docs/benchmark-data/2026-12-19-i7-1165g7-b81/fma_serial.rs`, built as an example of `otfft-bench-core` for the run and not kept there: `cargo run --release -p otfft-bench-core --example fma_serial -- 7 fma_serial.csv`; summary `python -I summarize.py fma_serial.csv`. Data, log and scripts in that folder. One thread, pinned, raised priority (D76); each case timed with `otfft_bench_measure::measure_samples` (5 samples of 20 ms), all its variants right after each other, the order rotated every round; seven rounds of about 100 s. Forward, no scale; complex in place with a buffer of `scratch_len()`. Every output matched the first variant of its case within `1e-9 N` in every bin.
*   **Result, the one-thread two-phase transform:** `new` (two-phase on one thread, complex 2^19 to 2^22, real from 2^20) over the same plan with `with_threads(0)` (plain), median of the seven rounds, in brackets the rounds below 1.0:

    | log2 N | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex | 0.99 (5) | 1.00 (2) | 1.01 (2) | **1.32** (0) | **1.61** (0) | **1.32** (0) | **1.30** (0) | 1.01 (2) |
    | real | | 0.99 (4) | 1.00 (3) | 1.00 (3) | **1.34** (0) | **1.50** (0) | **1.19** (0) | **1.25** (0) |

    Complex 2^20: plain 15.6 ms, `new` 25.4 ms. Outside the range both are the same plan, and the ratio is 0.99x to 1.01x.
*   **Result, FMA:** `with_kernel_isa(n, class, Avx2Fma)` over `Avx2`, the same plain plan, median of seven rounds:

    | | up to 2^10 | 2^11 to 2^15 | 2^16 to 2^22 (real 2^23) |
    |--|--|--|--|
    | complex, per class | 0.88 to 1.00; `Dit16` 0.99 to 1.08 | 0.60 to 1.67 | 0.96 to 1.02 |
    | complex, fastest class FMA / fastest class | 0.91 to 0.99 | 0.85 to 1.24 | 0.99 to 1.01 |
    | real, per class | 0.91 to 1.05 (to 2^11) | 0.68 to 1.45 (2^12 to 2^15) | 0.97 to 1.02 |
    | real, fastest class | 0.93 to 1.01 | 0.97 to 1.09 | 0.98 to 1.01 |

    The default class on `Avx2Fma` over the plain default plan on `Avx2` (complex): 0.97x to 1.01x from 2^16 to 2^23.
*   **Reading:** on this machine FMA gains up to about 10% below 2^11 and nothing from 2^16; from 2^11 to 2^15 single classes swing both ways by up to 1.67x from round to round, which a change in the multiplication cannot do: the buffers are allocated again for every plan, and their placement (D124) is the likely cause, not tested. The one-thread two-phase transform that `new` picks from 2^19 to 2^22 takes 1.30x to 1.61x of the plain plan's time in every round, where on the Ryzen 9 3900X it took 0.75x to 0.85x (B32, B41). B79's "FMA alone 0.60x to 0.75x" was that (B80).
*   **Not claimed:** other machines; the inverse; the tile shapes of the two-phase transform (D57) were not varied here.


B82: otfft-rs against the C++ OTFFT's AVX2 backend over the goal's range, after D119 to D124 (D116, D127)
---------------------------------------------------------------------------------------------------------
*   **Machine:** AMD Ryzen 9 3900X (12 cores, 24 logical CPUs, AVX2), Ubuntu 26.04.1 LTS, desktop in use (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, `main` at 4086e75. C++ OTFFT `v11.6.0-rc4` release artefact `libotfft_c.so` (downloaded by the app, D132), backend `avx2` (D126, D127); every C++ plan reported `avx2`.
*   **Command:** the harness `docs/benchmark-data/2026-12-20-ryzen3900x-b82/goal_sweep.rs`, built as an example of `otfft-bench-core` for the run and not kept there: `cargo run --release -p otfft-bench-core --example goal_sweep -- libotfft_c.so avx2 3 sweep.csv`; summary `python -I summarize.py sweep.csv`. The cells of B70: complex `ComplexFft::new(n).with_threads(t)` `process` (buffer of `scratch_len()`) against `fwd0` / `inv`, real `RealFft::new(n).with_threads(t)` `process_fwd` / `process_inv` against `fwd0` / `inv`, no scale; 2^4 to 2^22 on one thread (pinned, raised priority, D76), 2^16 to 2^22 on 4, 12 and 24 threads (unpinned, D82). Each cell timed with `otfft_bench_measure::measure_samples` (5 samples of 20 ms), both libraries right after each other, the order swapped every round; three rounds of 56 to 57 s.
*   **Result** (otfft-rs time / C++ time, median of the three rounds; `*`: the rounds differ by more than 0.1):
    
    threads 1
    
    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.78 | 0.95 | 1.23 | 1.56 | 1.31 | 1.31 | 1.40* | 1.33* | 0.96 | 1.30* | 1.24 | 1.26* | 1.14 | 1.05 | 0.69 | 0.97 | 1.12 | 1.03* | 1.11* |
    | complex inv | 0.76 | 0.91 | 1.22 | 1.31 | 1.25 | 1.27 | 1.39* | 1.29 | 0.97 | 1.33 | 1.24* | 1.24 | 1.14 | 1.04 | 0.69 | 1.00 | 1.11* | 1.01 | 1.07 |
    | real fwd | 1.37 | 1.36 | 1.83 | 1.87 | 1.91 | 1.36* | 1.43 | 1.36 | 1.37 | 0.92* | 1.24 | 1.08 | 1.22 | 1.08 | 0.99 | 0.76 | 1.33* | 1.18 | 1.02 |
    | real inv | 1.42 | 1.07 | 0.99 | 1.27 | 1.29 | 1.17 | 1.21 | 1.21 | 1.30 | 0.94* | 1.15 | 1.08 | 1.17 | 1.09 | 1.03 | 0.85 | 1.00* | 0.98 | 0.97 |
    
    threads 4
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.07* | 1.29 | 1.29* | 1.27 | 1.08* | 1.18* | 1.31* |
    | complex inv | 1.10 | 1.38* | 1.24* | 1.34* | 1.04* | 1.09* | 1.30* |
    | real fwd | 1.17 | 1.06 | 1.15 | 1.25 | 1.11 | 1.11* | 1.10* |
    | real inv | 1.16 | 1.08* | 1.12* | 0.86 | 0.98* | 0.94 | 1.06* |
    
    threads 12
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.32 | 1.22 | 1.06* | 1.05 | 0.95* | 1.05 | 1.03 |
    | complex inv | 1.31* | 1.21* | 1.23* | 1.01* | 0.83* | 1.00 | 1.04* |
    | real fwd | 1.23 | 1.08 | 0.89 | 1.05 | 1.02* | 0.92* | 0.95 |
    | real inv | 1.16 | 1.09 | 0.97 | 0.64* | 1.01 | 0.85* | 0.93 |
    
    threads 24
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.03* | 1.28* | 1.09* | 1.37* | 1.03* | 1.12* | 1.13* |
    | complex inv | 0.02* | 1.13* | 1.03* | 1.26* | 1.15* | 1.03* | 1.12* |
    | real fwd | 1.21 | 1.07 | 1.01 | 1.17* | 1.21* | 1.07* | 1.05 |
    | real inv | 1.15 | 1.08 | 1.05 | 0.76 | 1.27* | 1.00* | 0.97 |
*   **Seen:** on one thread the complex transform is at or below the C++ time at 2^4, 2^5, 2^12, 2^18 and 2^19, and 1.14x to 1.56x at 2^6 to 2^11 and 2^13 to 2^16; the real forward 1.36x to 1.91x from 2^4 to 2^12. Against B70 (`AUTO` of `rc3`, which is AVX2 on this CPU) the complex transform at 2^6 to 2^11 fell from 1.34x to 2.05x to 1.23x to 1.56x (D119 to D124); 2^13 to 2^15 stayed at 1.24x to 1.33x. The real FFT on 24 threads at 2^19 is now 0.76x. Threads below 2^19 stay at 1.06x to 1.38x on 4 and 12 threads.
*   **Odd:** the complex inverse at 2^16 on 24 threads (0.02) came from the C++ library in all three rounds (about 49 ms against about 1 ms on 12 threads), as its real inverse at 2^20 in B70; left out of the conclusions.
*   **Not claimed:** other machines; the scaled functions.

B83: the rows of the first-stage table padded off the 4 KB grid (D135)
---------------------------------------------------------------------
*   **Machine and compiler:** as B82. `main` at 4086e75 against the change.
*   **Command:** the probe `docs/benchmark-data/2026-12-20-ryzen3900x-b83/dif8_probe.rs` (an example of `otfft-bench-core`, not kept there), built from `main` and from the change: one class at one length, `ComplexFft::with_kernel(n, k)` `process` forward, no scale, in a loop for 0.3 s on CPU 2 (`taskset -c 2`), the data 16 bytes after a 4 KB boundary (as a large `Vec`), the work space exactly `n` values (so `process` uses it as it is), either `n` values after the data (on its 4 KB grid) or 512 bytes further; the two builds alternately, the order swapped every round, three rounds; summary `python -I summarize.py ab.txt`. Also, with `perf` 7.0: `perf stat -e cycles,instructions` and `perf record` of the probe, and of `cpp_probe.rs` (the C++ library's `fwd0` in a loop), at 2^13 and 2^15.
*   **Result** (µs per call, median of three rounds, `main` -> change (ratio)):

    | class | work space | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 |
    |--|--|--|--|--|--|--|--|--|--|
    | `Dif4` | on the grid | 2.1 -> 2.1 (1.00) | 4.8 -> 4.8 (1.00) | 9.1 -> 9.1 (1.00) | 23.7 -> 23.6 (0.99) | 51.9 -> 48.7 (0.94) | 105.2 -> 104.8 (1.00) | 221.1 -> 220.4 (1.00) | 524.7 -> 560.1 (1.07) |
    | `Dif4` | +512 B | 2.1 -> 2.1 (0.99) | 4.8 -> 4.8 (1.00) | 9.0 -> 9.0 (1.00) | 23.8 -> 23.4 (0.99) | 48.2 -> 47.2 (0.98) | 103.5 -> 103.4 (1.00) | 205.0 -> 205.8 (1.00) | 519.0 -> 514.8 (0.99) |
    | `Dif8` | on the grid | 2.2 -> 2.2 (1.01) | 4.7 -> 4.9 (1.03) | 12.6 -> 12.7 (1.01) | 34.4 -> 35.1 (1.02) | 86.9 -> 73.8 (0.85) | 199.9 -> 173.7 (0.87) | 446.7 -> 389.2 (0.87) | 852.9 -> 868.5 (1.02) |
    | `Dif8` | +512 B | 2.2 -> 2.2 (1.00) | 4.4 -> 4.5 (1.03) | 9.0 -> 9.1 (1.02) | 24.8 -> 25.1 (1.01) | 66.0 -> 52.4 (0.79) | 135.6 -> 110.1 (0.81) | 293.3 -> 248.8 (0.85) | 522.6 -> 549.3 (1.05) |
    | `Dif16` | on the grid | 2.7 -> 2.6 (0.96) | 7.4 -> 7.1 (0.96) | 49.3 -> 49.1 (1.00) | 49.1 -> 49.6 (1.01) | 126.9 -> 98.2 (0.77) | 282.4 -> 226.6 (0.80) | 1082.5 -> 951.4 (0.88) | 1162.3 -> 1156.4 (0.99) |
    | `Dif16` | +512 B | 2.8 -> 2.6 (0.95) | 6.0 -> 5.7 (0.95) | 24.6 -> 24.4 (0.99) | 48.2 -> 48.8 (1.01) | 126.6 -> 97.6 (0.77) | 259.3 -> 212.7 (0.82) | 652.4 -> 534.2 (0.82) | 1151.2 -> 1139.4 (0.99) |

*   **Found before the change** (`Dif8`, 2^15, work space +512 B): 1.21 million instructions and about 560,000 cycles per call against 1.58 million and 460,000 for `Dif4`: `Dif8` waits, it does not compute more. `perf record`: the first stage 34% of the time, the three middle stages 47%, the last stage 10%, the copy after an odd number of stages (`memmove`) 9%. The C++ library's `Dif8` at 2^15 took 81 µs, about 348,000 cycles: its three middle stages (`fwdcore<4096,8>`, `<512,64>`, `<64,512>`) 59%, its first and last stages (inlined into `fwd0`) 41%, no copy. With the data moved 1 to 3 KB from a page boundary, our `Dif8` took 0.81x to 0.86x of its time at 2^14 and 2^15: the 8 input streams of the first stage and the 7 rows of its table (each `n / 8` values, 64 KB at 2^15) all fell into the same set of the 8-way L1 cache.
*   **Reading:** `Dif8` takes 0.79x to 0.87x and `Dif16` 0.77x to 0.88x of its time at 2^14 to 2^16, where the rows are at least 4 KB long; below that and at 2^17 (no table above `FIRST_TABLE_MAX`) the change is within the noise, as is `Dif4`, which has no such table (its 1.07 at 2^17 on the grid is one length of a class the change does not touch). `Dif8` stays slower than `Dif4` at 2^14 to 2^16 (52 against 47 µs at 2^14, 249 against 206 µs at 2^16, work space +512 B).
*   **Not claimed:** other machines; the default plans, which use `Dif8` with a table only at 2^6 and 2^9 and `Dif16` at 2^7, where the rows are shorter than 4 KB.

B84: the last stage in place in the data where the stage count is odd (D136)
---------------------------------------------------------------------------
*   **Machine and compiler:** as B82. The previous commit (bb49054) against the change.
*   **Command:** (1) the probe of B83 (`docs/benchmark-data/2026-12-20-ryzen3900x-b83/dif8_probe.rs`), built from bb49054 and from the change, the two run alternately, three rounds, as B83; `python -I ../2026-12-20-ryzen3900x-b83/summarize.py ab.txt`. (2) The sweep of B82 (`goal_sweep.rs`) on the change, three rounds of 56 to 57 s; `python -I compare.py ../2026-12-20-ryzen3900x-b82/sweep.csv sweep.csv` divides its otfft-rs times by those of B82. Data in `docs/benchmark-data/2026-12-20-ryzen3900x-b84/`. Also `perf record` of the probe, `Dif8` at 2^15.
*   **Result** (1), µs per call, median of three rounds, bb49054 -> change (ratio):

    | class | work space | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 |
    |--|--|--|--|--|--|--|--|--|--|
    | `Dif4` | on the grid | 2.1 -> 2.0 (0.93) | 4.8 -> 4.8 (1.00) | 9.1 -> 9.1 (1.00) | 23.5 -> 22.1 (0.94) | 48.0 -> 43.3 (0.90) | 104.9 -> 108.3 (1.03) | 212.0 -> 212.0 (1.00) | 524.1 -> 518.4 (0.99) |
    | `Dif4` | +512 B | 2.1 -> 1.9 (0.92) | 4.8 -> 4.8 (1.00) | 9.0 -> 9.0 (1.00) | 23.7 -> 21.8 (0.92) | 48.1 -> 42.9 (0.89) | 105.8 -> 103.9 (0.98) | 206.4 -> 206.7 (1.00) | 527.8 -> 487.4 (0.92) |
    | `Dif8` | on the grid | 2.2 -> 2.2 (1.00) | 4.8 -> 4.8 (0.99) | 12.6 -> 12.6 (1.00) | 35.6 -> 33.3 (0.94) | 73.7 -> 66.6 (0.90) | 173.0 -> 141.9 (0.82) | 398.8 -> 400.5 (1.00) | 853.5 -> 849.3 (1.00) |
    | `Dif8` | +512 B | 2.2 -> 2.2 (1.01) | 4.5 -> 4.5 (1.00) | 9.2 -> 9.1 (0.99) | 25.4 -> 23.5 (0.93) | 52.6 -> 47.5 (0.90) | 112.4 -> 99.6 (0.89) | 245.7 -> 238.8 (0.97) | 530.3 -> 548.8 (1.03) |
    | `Dif16` | on the grid | 2.6 -> 2.4 (0.92) | 7.1 -> 5.1 (0.73) | 49.0 -> 48.9 (1.00) | 48.5 -> 50.5 (1.04) | 99.0 -> 98.7 (1.00) | 224.0 -> 224.9 (1.00) | 951.6 -> 946.1 (0.99) | 1151.5 -> 1187.9 (1.03) |
    | `Dif16` | +512 B | 2.7 -> 2.4 (0.91) | 5.7 -> 5.2 (0.90) | 24.3 -> 24.4 (1.00) | 48.3 -> 48.2 (1.00) | 99.3 -> 98.1 (0.99) | 200.1 -> 200.1 (1.00) | 532.0 -> 532.6 (1.00) | 1134.0 -> 1159.5 (1.02) |

    The lengths with an odd number of stages: `Dif4` 2^10, 2^13, 2^14, 2^17; `Dif8` 2^13 to 2^15; `Dif16` 2^10, 2^11. `perf record` of `Dif8` at 2^15: no `memmove` (9% before, B83), the last stage 10%.
*   **Result** (2), otfft-rs time / B82's, the default plans on one thread (two runs, so about 0.05 of noise either way):

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.02 | 1.03 | 1.01 | 0.93 | 1.07 | 0.92 | 0.88 | 1.00 | 1.01 | 0.90 | 0.84 | 0.96 | 0.96 | 1.04 | 0.91 | 0.96 | 0.93 | 0.92 | 0.97 |
    | complex inv | 1.01 | 1.04 | 1.01 | 0.94 | 1.05 | 0.91 | 0.89 | 0.99 | 1.00 | 0.87 | 0.81 | 0.98 | 1.02 | 0.96 | 0.88 | 0.94 | 0.92 | 0.95 | 0.96 |
    | real fwd | 1.00 | 1.00 | 0.76 | 0.84 | 0.84 | 0.97 | 0.93 | 0.94 | 1.02 | 1.01 | 0.95 | 0.94 | 0.96 | 0.94 | 0.99 | 0.95 | 0.92 | 0.95 | 0.95 |
    | real inv | 1.02 | 1.02 | 1.01 | 0.99 | 1.04 | 1.07 | 0.99 | 0.97 | 1.01 | 1.10 | 1.01 | 0.98 | 1.03 | 1.01 | 1.06 | 1.00 | 0.97 | 0.96 | 0.93 |

    And against the C++ OTFFT's AVX2 backend, one thread, median of the three rounds (`*`: rounds differ by more than 0.1):

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.80* | 0.97 | 1.26 | 1.48 | 1.35 | 1.20 | 1.25 | 1.34* | 0.97 | 1.16* | 1.06* | 1.25* | 1.11 | 1.11* | 0.62 | 0.91 | 1.03* | 0.96* | 1.18 |
    | complex inv | 0.77 | 0.94 | 1.21 | 1.24 | 1.32 | 1.14 | 1.21* | 1.29 | 0.97 | 1.15* | 1.06 | 1.23 | 1.12 | 0.96* | 0.64 | 0.94 | 1.00 | 0.94 | 1.16 |
    | real fwd | 1.37 | 1.37 | 1.38 | 1.57 | 1.63 | 1.36 | 1.33 | 1.26 | 1.41 | 0.95 | 1.18 | 1.04 | 1.17 | 1.07 | 0.95 | 0.72 | 1.27 | 1.18 | 1.05* |
    | real inv | 1.43 | 1.09 | 0.99 | 1.23 | 1.31 | 1.21 | 1.18 | 1.18 | 1.29 | 1.01 | 1.14 | 1.06 | 1.17 | 1.09 | 1.04 | 0.83 | 0.93 | 0.93* | 0.90 |
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.65* | 1.42 | 1.06* | 1.14 | 0.95* | 1.03* | 1.03* |
    | complex inv | 1.52* | 1.42 | 1.02* | 1.08 | 0.77* | 1.01 | 1.00 |
    | real fwd | 1.18 | 1.04 | 0.85 | 1.08* | 1.10* | 1.24* | 1.03 |
    | real inv | 1.18 | 1.08 | 0.99 | 0.64* | 0.94* | 0.95* | 0.91 |
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.66* | 1.32* | 1.00* | 1.33 | 1.47* | 1.09 | 1.12* |
    | complex inv | 1.79* | 1.36 | 1.08 | 1.33* | 1.14* | 0.93* | 1.19 |
    | real fwd | 1.18 | 1.07 | 0.81 | 1.16* | 1.23* | 1.34* | 1.07 |
    | real inv | 1.18 | 1.08 | 1.07* | 0.70* | 1.40* | 1.06* | 1.00 |
*   **Reading:** where the stage count is odd the class takes 0.89x to 0.94x (`Dif4`; 0.99x at 2^17 with the work space on the grid), 0.82x to 0.94x (`Dif8`), 0.73x to 0.92x (`Dif16`) of its time; elsewhere 0.97x to 1.04x, the noise of the probe. The default complex plan takes 0.88x to 0.89x at 2^10, 0.87x to 0.90x at 2^13, 0.81x to 0.84x at 2^14 and 0.91x to 0.92x at 2^9 (`Dif8`, three stages) of its B82 time; against the C++ library 1.06x at 2^14 (was 1.24x), 1.15x to 1.16x at 2^13 (was 1.30x to 1.33x), 1.21x to 1.25x at 2^10 (was 1.39x to 1.40x). `Dif8` is now faster than `Dif4` at 2^15 (99.6 against 103.9 µs, work space +512 B) and still slower at 2^13 and 2^14. The real FFT's changes (0.76x to 0.84x forward at 2^6 to 2^8, 1.07x to 1.10x inverse at 2^9 and 2^13) are at lengths whose half plans have an even stage count or none, so they are not this change; they are left to a measurement in one process.
*   **Not claimed:** other machines; threads (their tiles have their own stage counts; not compared here).

B85: the middle radix-8 stage alone against the C++ OTFFT's, and in the C++ store order (D137)
---------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at ae8c5f3. C++: `fwdcore<n, s>` of `otfft_avxdif8.h` (DEWETRON/otfft `origin/master` at 354af74, read with `git archive`), built with g++ 15.2.0 (Ubuntu 15.2.0-16ubuntu1) and the AVX2 backend's flags of its `CMakeLists.txt` (`-O3 -std=c++11 -frounding-math -fno-finite-math-only -fopenmp -mno-avx512f -mavx2 -mfma -DUSE_AVX2 -DOTFFT_NAMESPACE=OTFFT_AVX2`), once with `-mno-fma` instead of `-mfma`; `inc/otfft_config.h` written by hand with SSE2, AVX and AVX2.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b85/stage.cpp` (C++) and `docs/benchmark-data/2026-12-20-ryzen3900x-b85/mid_probe.rs` (Rust, an example of `otfft-bench-core` with a hidden hook in `src/lib.rs` for the run, neither kept) time each middle stage of a 2^15 transform alone (n = 4096, 512, 64; s = 8, 64, 512), source on a page boundary + DOFF bytes, destination GAP after its end, twiddle table of the plan (C++ `init_Wt(8, N, W)`); 0.3 s per stage on CPU 2, the binaries one after the other for each placement, three rounds. (3): the probe of B83 for the whole `Dif8` transform, `main` against the change, as B84. Data and `summarize.py` in `docs/benchmark-data/2026-12-20-ryzen3900x-b85/`.
*   **Result:**

    (1) µs, median of three rounds
    
    | placement | stage | C++ FMA | C++ no FMA | Rust | Rust / C++ FMA |
    |--|--|--:|--:|--:|--:|
    | page + 0 B, gap 0 B | n=4096 s=8 | 19.2 | 19.2 | 24.5 | 1.28 |
    | page + 0 B, gap 0 B | n=512 s=64 | 17.1 | 17.2 | 21.4 | 1.25 |
    | page + 0 B, gap 0 B | n=64 s=512 | 20.2 | 19.6 | 30.6 | 1.51 |
    | page + 16 B, gap 512 B | n=4096 s=8 | 21.6 | 21.7 | 25.8 | 1.19 |
    | page + 16 B, gap 512 B | n=512 s=64 | 18.3 | 18.1 | 20.6 | 1.13 |
    | page + 16 B, gap 512 B | n=64 s=512 | 18.7 | 18.9 | 20.8 | 1.11 |
    | page + 0 B, gap 512 B | n=4096 s=8 | 19.1 | 19.5 | 24.5 | 1.28 |
    | page + 0 B, gap 512 B | n=512 s=64 | 16.1 | 16.6 | 19.4 | 1.20 |
    | page + 0 B, gap 512 B | n=64 s=512 | 15.8 | 16.3 | 18.8 | 1.19 |
    | page + 2048 B, gap 0 B | n=4096 s=8 | 18.8 | 19.2 | 24.0 | 1.28 |
    | page + 2048 B, gap 0 B | n=512 s=64 | 17.1 | 17.3 | 21.8 | 1.27 |
    | page + 2048 B, gap 0 B | n=64 s=512 | 20.2 | 19.5 | 30.4 | 1.50 |
    
    (2) µs, median of three rounds, ratio to C++
    
    | placement | stage | C++ | Rust before | Rust after |
    |--|--|--:|--:|--:|
    | page + 0 B, gap 0 B | n=4096 s=8 | 18.8 | 23.2 (1.23) | 22.7 (1.21) |
    | page + 0 B, gap 0 B | n=512 s=64 | 16.4 | 20.1 (1.23) | 19.1 (1.16) |
    | page + 0 B, gap 0 B | n=64 s=512 | 19.1 | 29.7 (1.55) | 20.8 (1.09) |
    | page + 16 B, gap 512 B | n=4096 s=8 | 21.0 | 25.1 (1.20) | 24.5 (1.17) |
    | page + 16 B, gap 512 B | n=512 s=64 | 17.6 | 20.1 (1.14) | 19.8 (1.12) |
    | page + 16 B, gap 512 B | n=64 s=512 | 18.6 | 20.5 (1.10) | 19.6 (1.05) |
    | page + 0 B, gap 512 B | n=4096 s=8 | 19.1 | 24.5 (1.28) | 22.9 (1.20) |
    | page + 0 B, gap 512 B | n=512 s=64 | 16.2 | 19.0 (1.17) | 18.5 (1.14) |
    | page + 0 B, gap 512 B | n=64 s=512 | 15.7 | 19.1 (1.22) | 17.4 (1.11) |
    
    (3) Dif8, µs, main -> change (ratio)
    
    | work space | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 |
    |--|--|--|--|--|--|--|--|--|
    | on the grid | 2.2 -> 2.2 (0.99) | 4.8 -> 4.9 (1.02) | 12.5 -> 12.5 (0.99) | 33.0 -> 30.0 (0.91) | 67.6 -> 60.9 (0.90) | 138.2 -> 125.4 (0.91) | 389.7 -> 342.6 (0.88) | 826.6 -> 728.9 (0.88) |
    | +512 B | 2.2 -> 2.2 (0.99) | 4.5 -> 4.5 (1.01) | 9.1 -> 9.2 (1.01) | 23.6 -> 23.4 (0.99) | 47.7 -> 47.3 (0.99) | 97.7 -> 97.7 (1.00) | 238.3 -> 235.4 (0.99) | 520.7 -> 510.1 (0.98) |

*   **Reading:** timed alone, our middle stage took 1.10x to 1.28x of the C++ stage's time, and 1.50x to 1.56x at stride 512 when the destination starts right after the source (as a work space of exactly `len()` values does), where the C++ stage is not slowed. The C++ library's FMA does not matter here (with and without it within 0.05). In the C++ store order (D137) the stride-512 stage takes 1.05x to 1.11x of the C++ time and the others 1.12x to 1.21x; the whole `Dif8` transform with its work space on the data's 4 KB grid 0.88x to 0.91x of its time from 2^13, and within the noise (0.98x to 1.02x) off it or below 2^13. The stride-8 stage stays at 1.17x to 1.21x of the C++ time.
*   **Counters** (`perf stat -e cycles,instructions,ls_bad_status2.stli_other,ls_stlf`, one run of each stage binary, the three stages in both directions, 0.3 s each, so the counts cover the same time, not the same work): store-to-load interlocks (`stli_other`) with the work space right after the data 36.5 million (Rust before), 63.6 million (after), 56.2 million (C++); with a gap of 512 B 12.0, 47.7 and 59.6 million. Store-to-load forwards (`ls_stlf`) 0.35 to 0.73 billion for Rust, 1.85 to 1.94 billion for C++ (its spilled values read back from the stack). The faster stride-512 stage in the new order does not come with fewer interlocks.
*   **Not claimed:** other machines; the default plans, which use `Dif8` only at 2^9 and 2^6 (no stage with stride 4 or more at 2^6); a cause for the gain.

B86: `new(64)` and `new(128)` with their two stages in one function (D138)
-------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 7144f61 against the change.
*   **Command:** (1) the probe of B83 with a plan from `new` (`docs/benchmark-data/2026-12-20-ryzen3900x-b86/dif8_probe.rs`, kernel argument `new`), built from `main` and from the change, run alternately (the order swapped every round), 0.5 s per run on CPU 2, five rounds; `python -I summarize.py ab.txt`. (2) The sweep of B82 (`goal_sweep.rs`) on the change, three rounds of 56 to 57 s; compared with the sweep of B84 by `python -I ../2026-12-20-ryzen3900x-b84/compare.py ../2026-12-20-ryzen3900x-b84/sweep.csv sweep.csv`. Also `perf stat` and `perf record` of the probe at 2^6 and 2^7.
*   **Result** (1):

    | N | main, ns | change, ns | change / main |
    |--:|--|--|--:|
    | 2^5 | 31.9 (31.2 to 40.5) | 40.4 (31.2 to 40.9) | 1.27 |
    | 2^6 | 74.5 (74.4 to 75.0) | 59.7 (58.0 to 60.0) | 0.80 |
    | 2^7 | 205.6 (204.9 to 206.3) | 147.1 (145.3 to 150.3) | 0.72 |
    | 2^8 | 405.3 (402.9 to 406.7) | 409.4 (407.8 to 409.8) | 1.01 |

*   **Result** (2), otfft-rs time / B84's, the default plans on one thread (two runs, so about 0.05 of noise either way):

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.01 | 1.23 | 0.79 | 0.80 | 1.02 | 0.97 | 0.98 | 1.01 | 1.00 | 1.01 | 1.03 | 1.06 | 1.00 | 0.89 | 1.00 | 1.01 | 0.99 | 1.01 | 1.02 |
    | complex inv | 1.01 | 1.26 | 0.80 | 0.81 | 1.01 | 0.99 | 1.02 | 1.04 | 1.10 | 1.04 | 1.12 | 1.07 | 0.99 | 1.09 | 1.11 | 1.03 | 1.01 | 1.02 | 1.11 |
    | real fwd | 0.99 | 1.00 | 0.99 | 0.93 | 0.90 | 1.01 | 0.96 | 1.00 | 1.02 | 1.00 | 1.02 | 0.99 | 1.03 | 0.98 | 1.02 | 1.02 | 1.05 | 0.99 | 1.01 |
    | real inv | 0.97 | 0.98 | 1.02 | 0.82 | 0.79 | 0.95 | 0.95 | 0.91 | 0.99 | 0.97 | 0.98 | 1.03 | 1.05 | 1.01 | 1.00 | 1.01 | 0.99 | 0.99 | 0.98 |

    And against the C++ OTFFT's AVX2 backend, one thread, median of the three rounds (`*`: rounds differ by more than 0.1):

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.80 | 1.19* | 0.99 | 1.19 | 1.38 | 1.16 | 1.26 | 1.32* | 0.97 | 1.16* | 1.17* | 1.25* | 1.10 | 0.96 | 0.62 | 0.92 | 1.02* | 0.96* | 1.21 |
    | complex inv | 0.76 | 1.15* | 0.96 | 1.01 | 1.30 | 1.11 | 1.22 | 1.32 | 1.04 | 1.14* | 1.11* | 1.23 | 1.10 | 1.05 | 0.67 | 0.92 | 1.01 | 0.94* | 1.24 |
    | real fwd | 1.36 | 1.37 | 1.39 | 1.50 | 1.47 | 1.36 | 1.28 | 1.25 | 1.41 | 0.97 | 1.23 | 1.08 | 1.19 | 1.05* | 0.96* | 0.74 | 1.30 | 1.14 | 0.98* |
    | real inv | 1.41 | 1.08 | 1.05 | 1.03 | 1.05 | 1.20 | 1.14 | 1.09 | 1.30 | 1.01 | 1.12 | 1.08 | 1.21 | 1.08 | 1.04* | 0.82 | 0.92 | 0.94 | 0.89 |
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.45* | 1.30 | 1.06 | 1.07 | 0.96 | 0.99 | 1.03* |
    | complex inv | 1.44* | 1.35 | 1.05 | 1.06 | 0.84* | 1.01 | 1.08* |
    | real fwd | 1.17 | 1.02 | 0.84 | 1.14* | 1.10 | 1.18 | 1.02 |
    | real inv | 1.18 | 1.07 | 0.86 | 0.72 | 1.04* | 0.90* | 0.95 |
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.64 | 1.31* | 1.03* | 1.28* | 1.07* | 1.11* | 1.17 |
    | complex inv | 1.74* | 1.28 | 1.03* | 1.29 | 0.91* | 0.93* | 1.13 |
    | real fwd | 1.17 | 1.04* | 0.84 | 1.20* | 1.21 | 1.15* | 1.05 |
    | real inv | 1.19 | 1.07 | 0.94* | 0.79* | 1.22* | 1.26* | 0.95* |
*   **Found:** at 2^6 the default plan (`Dif8`) ran about 1,216 instructions and 320 cycles per call against about 835 and 255 for the C++ library: of the 4 iterations of the first stage's loop, the stage's set-up, the driver and the work space; at 2^7 (`Dif16`) about 2,840 and 880 against 1,790 and 550. The first version of `dif8_64` zeroed its stack array: a `memset` of 16% of the instructions, so the array is left uninitialised; `dif16_128` gained from 180 to about 147 ns only when its radix-16 loop was compiled with the length as a constant (`Fixed`), as the optimiser did not inline the loop into it. The same for the radix-8 loops of `dif8_64` changed nothing and was left out.
*   **Reading:** `new(64)` takes 0.80x and `new(128)` 0.72x of its time; against the C++ library 0.96x to 0.99x at 2^6 (was 1.21x to 1.26x in B84) and 1.01x to 1.19x at 2^7 (was 1.24x to 1.48x). The real inverse at 2^7 and 2^8, whose half plans are 64 and 128, takes 0.79x to 0.82x of its B84 time, the forward 0.90x to 0.93x. Other lengths within the noise.
*   **Odd:** `new(32)` (the register transform of D58, not changed here) takes about 31 or about 40 ns depending on the process, in both builds (eight runs each: 31.1 to 40.7 ns), with the same instructions per call; so the 2^5 column of (2) (1.23x and 1.26x, one process) and the median of (1) at 2^5 (1.27x) say which processes were slow, not that the change is. Likely where the stack and the data fall; not looked into.
*   **Not claimed:** other machines; plans from `with_kernel`, `with_isa` or a tuning table (they run the stages, as for 16 and 32); SSE2, NEON and scalar plans.

B87: the real forward transform: the split with a constant scale, the input read directly by 64 and 128 (D139)
-------------------------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 2023a94 against the change.
*   **Command:** (1) `docs/benchmark-data/2026-12-20-ryzen3900x-b87/real_probe.rs` (an example of `otfft-bench-core`, not kept there): `RealFft::new(n)` `process_fwd` with `Scale::None` in a loop for 0.3 s on CPU 2 (or the C++ OTFFT's `fwd0`, AVX2 backend), built from `main` and from the change, run alternately (the order swapped every round), three rounds; `python -I summarize.py ab.txt`. (2) The sweep of B82 (`goal_sweep.rs`) on the change, three rounds of 56 s. Also `perf stat` and `perf record` of the probe for both libraries at 2^5 to 2^10.
*   **Found** (before the change, 2^8): otfft-rs about 3,830 instructions and 1,316 cycles per call, the C++ library about 2,780 and 878. Ours: the split 37% of the cycles, the 128-point transform 48%, a `memmove` 8% (the input copied into place: a plan on the `small_simd` path took no outside source, D56); the C++ library: `splitForward` 36%, its `Dif16` 60% (`fwd0From` reads the input in the first stage). Our AVX2 split ran about 40 instructions per pair of bins against the same formula as `splitPair`: the scale was tested at run time (both products by it computed, then a branch), and the loop condition cost about 9 instructions.
*   **Result** (1):

    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^4 | 35.4 | 36.1 | 1.02 |
    | 2^5 | 46.1 | 47.2 | 1.02 |
    | 2^6 | 94.4 | 86.4 | 0.92 |
    | 2^7 | 147.7 | 121.1 | 0.82 |
    | 2^8 | 298.2 | 254.5 | 0.85 |
    | 2^9 | 654.7 | 587.4 | 0.90 |
    | 2^10 | 1228.1 | 1167.8 | 0.95 |
    | 2^11 | 2823.4 | 2639.3 | 0.93 |
    | 2^12 | 6628.9 | 6311.8 | 0.95 |
    | 2^13 | 12653.4 | 12030.0 | 0.95 |

*   **Result** (2), against the C++ OTFFT's AVX2 backend, median of the three rounds (`*`: rounds differ by more than 0.1):

    **1 thread**

    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.82 | 1.71* | 1.03 | 1.20 | 1.31 | 1.16 | 1.25 | 1.32 | 0.96 | 1.26* | 1.04* | 1.29* | 1.13 | 1.00* | 0.64 | 0.91 | 1.06* | 0.96* | 1.20 |
    | complex inv | 0.77 | 1.57* | 1.00 | 1.00 | 1.21 | 1.12 | 1.21 | 1.29 | 0.97 | 1.16 | 1.06* | 1.24 | 1.15 | 0.98* | 0.64 | 0.96 | 1.02 | 0.94 | 1.16 |
    | real fwd | 1.39 | 1.40 | 1.54* | 1.25 | 1.30 | 1.22 | 1.20 | 1.19 | 1.31 | 0.94 | 1.09 | 1.03 | 1.14 | 1.02 | 1.01 | 0.72 | 1.31* | 1.14* | 1.04 |
    | real inv | 1.77 | 1.08 | 1.34 | 1.06 | 1.06 | 1.20 | 1.13 | 1.10 | 1.28 | 1.00 | 1.07 | 1.07 | 1.20 | 1.08* | 0.97 | 0.83 | 0.93 | 0.94 | 0.90 |

    **4 threads**

    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.13* | 1.44* | 1.27* | 1.18* | 1.01* | 1.25 | 1.22 |
    | complex inv | 1.11 | 1.24 | 1.16* | 1.19* | 0.92* | 1.09 | 1.32* |
    | real fwd | 1.16 | 1.05 | 1.07 | 1.23 | 1.11* | 1.00 | 1.06* |
    | real inv | 1.23 | 1.09 | 1.06 | 0.90 | 0.88 | 0.79* | 0.99* |

    **12 threads**

    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.43* | 1.35* | 1.07 | 1.11 | 0.86* | 1.01* | 1.03* |
    | complex inv | 1.49* | 1.36 | 1.01 | 1.06* | 0.88* | 1.22* | 1.03* |
    | real fwd | 1.08 | 1.01* | 0.83* | 1.09 | 1.06 | 1.06* | 0.99 |
    | real inv | 1.24 | 1.09 | 1.02* | 0.65 | 1.04* | 0.91 | 0.93 |

    **24 threads**

    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.80* | 1.32 | 1.03* | 1.18* | 0.92* | 1.21* | 1.13 |
    | complex inv | 1.64* | 1.06* | 0.98 | 1.28 | 0.90* | 1.24* | 1.14 |
    | real fwd | 1.13 | 1.02 | 0.95* | 1.21 | 1.23* | 1.13* | 1.08* |
    | real inv | 1.19 | 1.08* | 1.02* | 0.78* | 1.24* | 1.02* | 0.93 |

*   **Reading:** the real forward transform takes 0.82x to 0.95x of its time from 2^6 to 2^13 (2^7 0.82x, 2^8 0.85x, where both changes apply); 2^4 and 2^5 (1.02x), whose split is scalar, do not change. Against the C++ library 1.19x to 1.31x from 2^7 to 2^12 (B86: 1.25x to 1.50x). In (2) the cells whose plans run the register transform of 32 or a straight-line one (complex 2^5, real 2^4 to 2^6), which this change does not touch, are off from B86 by up to 0.5 (complex 2^5 1.71x, real inverse 2^4 1.77x): the per-process effect of B86's *Odd*, so they are not read here.
*   **Not claimed:** other machines; the inverse (not changed); plans from `with_kernel_isa` (their half plans copy the input, as before).


B88: the AVX2 radix-2 last stage (D140)
---------------------------------------
*   **Machine and compiler:** as B82; `main` at 9b6aee2 against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b88/dif8_probe.rs` with the kernel `new` (`ComplexFft::new(n)`, forward, `Scale::None`, data at a page start) and `real_probe.rs` (`RealFft::new(n)` `process_fwd`, `Scale::None`), examples of `otfft-bench-core` not kept there, each 0.4 s per length on CPU 2, built from `main` and from the change and run alternately, five rounds; `python -I summarize.py ab.txt` (medians). Before: `perf record` of `real_probe` at 2^8, 2^10 and 2^12 for both libraries.
*   **Found** (before the change): at 2^12 the real forward transform spent 12.6% of its cycles in `ComplexFft::radix2`, the last stage of its 2048-point `Dif4` half plan (six stages, so out of place into the data). Its hot loop was the scalar remainder of the compiled loop, one complex value per step with three bounds checks; there was no AVX2 form. The same stage ends every default `Dif4` plan of odd `log2(N)` (2^11 to 2^17), in place when the stage count is odd (D136).
*   **Result:**
    
    complex
    
    | N | main, us | change, us | change / main |
    |--:|--:|--:|--:|
    | 2^10 | 1.78 | 1.79 | 1.01 |
    | 2^11 | 4.53 | 4.20 | 0.93 |
    | 2^12 | 8.38 | 8.36 | 1.00 |
    | 2^13 | 20.46 | 18.43 | 0.90 |
    | 2^14 | 41.71 | 42.24 | 1.01 |
    | 2^15 | 109.75 | 103.56 | 0.94 |
    | 2^16 | 219.72 | 219.40 | 1.00 |
    | 2^17 | 521.57 | 473.81 | 0.91 |
    
    real
    
    | N | main, us | change, us | change / main |
    |--:|--:|--:|--:|
    | 2^10 | 1.15 | 1.17 | 1.02 |
    | 2^11 | 2.66 | 2.65 | 1.00 |
    | 2^12 | 6.33 | 6.13 | 0.97 |
    | 2^13 | 12.00 | 11.97 | 1.00 |
    | 2^14 | 27.79 | 27.34 | 0.98 |
    | 2^15 | 58.28 | 58.64 | 1.01 |
    | 2^16 | 135.44 | 132.69 | 0.98 |
    | 2^17 | 280.44 | 282.03 | 1.01 |
    | 2^18 | 659.80 | 611.31 | 0.93 |

*   **Reading:** the complex transform takes 0.90x to 0.94x of its time at 2^11, 2^13, 2^15 and 2^17, the lengths whose default plan ends with the radix-2 stage; the even powers do not run it and stay within noise (1.00x to 1.01x). The real forward transform runs it in its half plan at 2^12, 2^14, 2^16 and 2^18: 0.93x to 0.98x there, the others 1.00x to 1.02x. The fastest single runs agree except at real 2^18 (0.96x) and complex 2^17 (0.85x), so those two cells are noisier than the rest.
*   **Also seen, not changed here:** in the same profiles our AVX2 split of the real forward transform took about 1.1x to 1.2x the time of the C++ `splitForward`, which has the same loop. LLVM compiles our half swap (`_mm256_permute2f128_pd` of one register with itself) to `vpermpd`, where the C++ build has `vperm2f128`. Forcing `vperm2f128` with inline assembly gave the real forward transform 0.95x to 0.97x of its time at 2^8 to 2^12 (three rounds, not saved), but that is a separate change.
*   **Not claimed:** other machines; the inverse; the scaled forms (they run the same loop with one product more); the comparison with the C++ library (not run again).


B89: the half swap of the real forward split as `vperm2f128` (D141)
--------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 4c9c1ad against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b89/real_probe.rs` (an example of `otfft-bench-core`, not kept there): `RealFft::new(n)` `process_fwd` with `Scale::None`, 0.4 s per length on CPU 2, built from `main` and from the change and run alternately (the order swapped every round), five rounds; `python -I summarize.py ab.txt` (medians). The machine code checked with `objdump -d`.
*   **Found:** B88's profiles: the loop of `real_split_fwd_pairs` has the shape of the C++ `splitPair`, but LLVM compiles our `_mm256_permute2f128_pd::<0x01>(z, z)` (three per pair of bins) to `vpermpd`, and the C++ build (GCC) has `vperm2f128`. On Zen 2 `vpermpd` with a 256-bit register is two micro-ops with about twice the latency.
*   **Result:**
    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^6 | 98.1 | 95.2 | 0.97 |
    | 2^7 | 121.8 | 115.9 | 0.95 |
    | 2^8 | 251.8 | 241.6 | 0.96 |
    | 2^9 | 599.3 | 580.1 | 0.97 |
    | 2^10 | 1166.7 | 1132.1 | 0.97 |
    | 2^11 | 2652.6 | 2588.3 | 0.98 |
    | 2^12 | 6124.8 | 5985.6 | 0.98 |
    | 2^13 | 11961.2 | 11682.6 | 0.98 |
    | 2^14 | 27276.0 | 27066.0 | 0.99 |
    | 2^16 | 137207.9 | 133479.8 | 0.97 |

*   **Reading:** the real forward transform takes 0.95x to 0.99x of its time from 2^6 to 2^16; the fastest single runs agree (0.95x to 0.98x). After the change the four forms of the split (`plain` and `fused`, with and without the scale) have `vperm2f128` and no `vpermpd`.
*   **Not claimed:** Intel CPUs (not measured: there both instructions are one micro-op, so no gain is expected); the inverse, which has no swap; the comparison with the C++ library (not run again).


B90: the goal sweep again after D139 to D141
--------------------------------------------
*   **Machine and compiler:** as B82; `main` at d6196bb.
*   **Command:** the sweep of B82, `cargo run --release -p otfft-bench-core --example goal_sweep -- ~/.local/share/otfft-bench/cpp/v11.6.0-rc4/libotfft_c.so avx2 3 sweep.csv` (`docs/benchmark-data/2026-12-20-ryzen3900x-b90/goal_sweep.rs`, not kept in `examples/`), three rounds of 56 to 57 s; `python -I summarize.py sweep.csv`. Ratio otfft-rs / C++ OTFFT (AVX2 backend), median of the three rounds; `*`: the rounds differ by more than 0.1.
*   **Result:**

    
    **1 thread**
    
    | transform | 2^4 | 2^5 | 2^6 | 2^7 | 2^8 | 2^9 | 2^10 | 2^11 | 2^12 | 2^13 | 2^14 | 2^15 | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 0.88 | 0.97 | 1.01 | 1.18 | 1.29 | 1.20 | 1.15* | 1.25 | 0.97 | 1.20* | 1.21* | 1.26 | 1.17* | 0.89* | 0.62 | 0.92 | 1.11 | 1.02* | 1.14* |
    | complex inv | 0.79 | 0.93 | 0.99 | 0.99 | 1.18 | 1.13 | 1.16 | 1.24 | 0.98 | 1.16* | 1.17 | 1.30 | 1.15 | 0.86 | 0.64 | 0.92 | 1.08 | 1.00 | 1.14 |
    | real fwd | 1.44 | 1.42 | 1.24 | 1.16 | 1.19 | 1.18 | 1.18 | 1.22 | 1.19 | 0.92 | 1.05 | 0.95 | 1.10 | 0.95 | 0.88 | 0.68 | 1.25 | 1.09 | 1.03 |
    | real inv | 1.25 | 1.34 | 1.01 | 1.06 | 1.05 | 1.22 | 1.17 | 1.11* | 1.24* | 1.01 | 1.04 | 1.03 | 1.16 | 1.00* | 0.88 | 0.80 | 0.92 | 0.98 | 0.95 |
    
    **4 threads**
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.10 | 1.13 | 1.25* | 1.22* | 1.06 | 1.08* | 1.42* |
    | complex inv | 1.15 | 1.08 | 1.18 | 1.27* | 1.05* | 1.06* | 1.35* |
    | real fwd | 1.07 | 0.99 | 1.01 | 1.14 | 1.05 | 1.04 | 1.19 |
    | real inv | 1.23* | 1.02 | 0.99* | 0.82 | 1.10* | 1.06* | 0.99* |
    
    **12 threads**
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.26* | 1.16* | 1.27* | 1.14 | 0.97* | 1.04* | 1.00* |
    | complex inv | 1.44* | 1.09* | 1.34* | 1.11 | 1.14* | 1.10* | 1.12* |
    | real fwd | 1.08 | 0.93 | 0.91 | 1.15* | 1.07 | 1.04 | 0.98 |
    | real inv | 1.14 | 1.01 | 0.95 | 0.57 | 1.00 | 1.00* | 0.90 |
    
    **24 threads**
    
    | transform | 2^16 | 2^17 | 2^18 | 2^19 | 2^20 | 2^21 | 2^22 |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | complex fwd | 1.26* | 1.12* | 1.36* | 1.27* | 1.13* | 1.11* | 1.11* |
    | complex inv | 1.91* | 1.09* | 1.31* | 1.29* | 1.05* | 1.10 | 1.11 |
    | real fwd | 1.09 | 0.94 | 0.83 | 1.04* | 1.18 | 1.51* | 1.01 |
    | real inv | 1.14 | 1.01 | 1.10 | 0.60* | 1.26 | 1.03 | 0.98 |

*   **Reading** (one thread, against B87): the complex transform at 2^11, 2^13, 2^15 and 2^17 is 1.25x, 1.20x, 1.26x and 0.89x (B87 1.32x, 1.26x, 1.29x, 1.00x; D140); the real forward 1.16x to 1.22x from 2^6 to 2^12 (B87 1.25x to 1.54x; D140, D141). Still above 1.15x on one thread: the real transforms at 2^4 and 2^5 (forward 1.42x to 1.44x, inverse 1.25x to 1.34x), the complex one at 2^7 to 2^11 and 2^13 to 2^16 (1.13x to 1.30x), the real inverse at 2^9, 2^10, 2^12 and 2^16 (1.16x to 1.24x). On 4 to 24 threads the complex transform is mostly 1.05x to 1.45x, with outliers that differ between rounds (`*`).
*   **Not claimed:** other machines.


B91: the short real transforms: a packed split up to 32, the inverse without pieces on one thread (D142)
-------------------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 9bb30ac against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b91/real_probe.rs` (an example of `otfft-bench-core`, not kept there): `RealFft::new(n)` `process_fwd`, or `process_inv` with `PROBE_INV=1` (input destroyed and not refilled, as in the sweep of B82), `Scale::None`, 0.25 s per length on CPU 2; the C++ OTFFT's `fwd0` / `inv` (AVX2 backend, rc4) by the same probe. Built from `main` and from the change; the three run in turn, five rounds; `python -I summarize.py ab.txt` (medians). Before: `perf record` and `perf stat` of the probe at 2^4 and 2^5 for both libraries.
*   **Found** (before the change): forward, 2^4: 665 instructions per call against the C++ library's 406 (with its FFI call); `split_fwd_bins` took 43% of the cycles at 2^4 and 50% at 2^5. It ran one `f64` at a time (`mulsd`, not packed), with the tests `k == 0` and `f != 1.0` inside the loop and a bounds check on `u`; the C++ `splitScalar` has one complex value per SSE2 register. Inverse, 2^4: `process_inv` itself took 49% of the cycles, about a third of that behind three integer divisions (`div`) from `split_pieces` and the `chunks` of the pieces, which ran on one thread too.
*   **Result:**
    
    forward
    
    | N | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^3 | 25.8 | 21.3 | 21.7 | 0.83 | 1.19 | 0.98 |
    | 2^4 | 37.4 | 31.7 | 26.7 | 0.85 | 1.40 | 1.19 |
    | 2^5 | 48.5 | 49.4 | 34.5 | 1.02 | 1.41 | 1.43 |
    | 2^6 | 81.5 | 80.6 | 65.4 | 0.99 | 1.25 | 1.23 |
    | 2^7 | 118.1 | 117.0 | 101.8 | 0.99 | 1.16 | 1.15 |
    | 2^8 | 260.7 | 266.7 | 206.5 | 1.02 | 1.26 | 1.29 |
    | 2^9 | 574.1 | 569.8 | 469.9 | 0.99 | 1.22 | 1.21 |
    | 2^10 | 1122.4 | 1100.1 | 961.3 | 0.98 | 1.17 | 1.14 |
    | 2^12 | 5997.7 | 6019.3 | 4678.5 | 1.00 | 1.28 | 1.29 |
    | 2^14 | 26545.4 | 26879.3 | 25768.9 | 1.01 | 1.03 | 1.04 |
    
    inverse
    
    | N | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^3 | 30.3 | 19.0 | 22.2 | 0.63 | 1.36 | 0.86 |
    | 2^4 | 38.6 | 28.3 | 28.0 | 0.73 | 1.38 | 1.01 |
    | 2^5 | 45.1 | 34.0 | 42.1 | 0.75 | 1.07 | 0.81 |
    | 2^6 | 75.1 | 71.2 | 75.4 | 0.95 | 1.00 | 0.94 |
    | 2^7 | 125.3 | 118.7 | 122.4 | 0.95 | 1.02 | 0.97 |
    | 2^8 | 263.5 | 254.2 | 253.2 | 0.96 | 1.04 | 1.00 |
    | 2^9 | 620.3 | 615.2 | 535.2 | 0.99 | 1.16 | 1.15 |
    | 2^10 | 1202.0 | 1178.3 | 1088.9 | 0.98 | 1.10 | 1.08 |
    | 2^12 | 6683.9 | 6662.3 | 5244.7 | 1.00 | 1.27 | 1.27 |
    | 2^14 | 29524.4 | 29763.7 | 28459.7 | 1.01 | 1.04 | 1.05 |

*   **Reading:** the forward transform takes 0.83x of its time at 2^3 and 0.85x at 2^4 (1.19x of the C++ time at 2^4, was 1.40x); the inverse 0.63x to 0.75x at 2^3 to 2^5 and 0.95x to 0.96x at 2^6 to 2^8, so at 2^3 to 2^8 it is at or below the C++ time (0.81x to 1.01x). From 2^9 both stay within 0.98x to 1.02x.
*   **Code placement:** the forward transform at 2^5 (and 2^6) depends on where the linker puts the code. One build of this change (the packed split without the inverse change) ran 2^5 in 37.6 to 44.3 ns, the final one in 49 ns, with the same instructions per call (673 to 675), and `main` is in the slow state too (48.5 ns). With the address randomisation off (`setarch -R`) and the stack moved in steps of 512 bytes the final build stays at 49 ns; rebuilt with `-C llvm-args=-align-all-functions=6` it runs 2^5 in 38.7 to 39.5 ns but 2^6 in 92 to 100 ns (80 ns without). So the 2^5 and 2^6 cells of B82 to B90 carry up to about 25% of layout, in either direction; Rust has no stable way to align one function (`#[align]` is not available on rustc 1.100). The 2^5 forward cell is not read here.
*   **Not claimed:** other machines; the scaled forms (the same loops, one product more); the forward transform at 2^5 and 2^6 (code placement, above). The AVX2 pairs for 16 and 32 were tried and are slower (2^4 45.6 ns against 36.1 ns on `main`), as the C++ library found below 64; a one-piece forward split on one thread from 2^6 was tried and dropped: 0.96x to 0.98x at 2^7 to 2^10 but slower at 2^5 and 2^6 in that build.


B92: the middle radix-4 stage in the C++ store order (D143)
-----------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 396b182 against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b92/dif8_probe.rs` with the kernel `new` (`ComplexFft::new(n)`, forward, `Scale::None`, data at a page start) built from `main` and from the change, and `cpp_probe.rs` (the C++ OTFFT's `fwd0`, AVX2 backend, rc4), examples of `otfft-bench-core` not kept there, 0.3 s per length on CPU 2; the three run in turn, five rounds; `python -I summarize.py ab.txt` (medians). Before: `perf record` of both probes at 2^8, 2^10 and 2^14, and every class at 2^8 to 2^16 with the probe's kernel argument.
*   **Found** (before the change): at 2^10 both libraries run `Dif4`; our three middle stages took about 355 ns each, the C++ `fwdcore<256, 4>`, `<64, 16>` and `<16, 64>` 409, 273 and 268 ns. The C++ stage handles four butterflies `q` to `q + 3` per step for `s >= 4` and stores each output stream's two vectors one after the other, as its radix-8 stage (D137); ours handled two per step.
*   **Result:**
    | N | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |
    |--:|--:|--:|--:|--:|--:|--:|
    | 2^6 | 59.0 | 59.1 | 58.7 | 1.00 | 1.01 | 1.01 |
    | 2^7 | 146.6 | 147.5 | 124.7 | 1.01 | 1.18 | 1.18 |
    | 2^8 | 381.2 | 369.0 | 299.3 | 0.97 | 1.27 | 1.23 |
    | 2^9 | 740.5 | 742.3 | 637.5 | 1.00 | 1.16 | 1.16 |
    | 2^10 | 1778.0 | 1705.4 | 1589.3 | 0.96 | 1.12 | 1.07 |
    | 2^11 | 4171.3 | 4012.3 | 3371.0 | 0.96 | 1.24 | 1.19 |
    | 2^12 | 8323.9 | 7996.5 | 8658.8 | 0.96 | 0.96 | 0.92 |
    | 2^13 | 18607.5 | 17680.8 | 18220.8 | 0.95 | 1.02 | 0.97 |
    | 2^14 | 40582.7 | 38745.7 | 39568.2 | 0.95 | 1.03 | 0.98 |
    | 2^15 | 104227.1 | 101572.9 | 83732.9 | 0.97 | 1.24 | 1.21 |
    | 2^16 | 217521.9 | 209439.3 | 196328.6 | 0.96 | 1.11 | 1.07 |
    | 2^17 | 470919.5 | 454517.5 | 501915.7 | 0.97 | 0.94 | 0.91 |

*   **Reading:** the default complex plans take 0.95x to 0.97x of their time at 2^8 and 2^10 to 2^17, all `Dif4`; 2^6, 2^7 and 2^9 (`Dif8`, `Dif16`) do not run the stage and stay at 1.00x to 1.01x. In this probe the change is at or below the C++ time at 2^6 and 2^12 to 2^14 and 2^17 (0.91x to 1.01x), and 1.07x to 1.23x at 2^7 to 2^11, 2^15 and 2^16.
*   **Classes** (with the change, two passes, ns): our `Dif8` is faster than `Dif4` only at 2^9 (742 against 807) and 2^15 (98,000 to 101,000 against 99,800 to 104,900); `Dif16` is the slowest from 2^9 (D120's stack arrays). The C++ library runs `Dif8` at 2^8 and 2^14 and `Dif4` at 2^10.
*   **Not claimed:** other machines; the inverse (the same loop with the other sign of `i`); the comparison over the sweep of B82, whose ratios at 2^13 and 2^14 (1.20x, 1.21x in B90) differ from this probe's (the two harnesses differ in buffers and timing; the difference is not investigated here).


B93: the middle radix-16 stage as a plain loop below 4096 points (D144)
-----------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 5991075 against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b93/dif8_probe.rs` (an example of `otfft-bench-core`, not kept there) with the kernel `Dif16` and `new`, forward, `Scale::None`, data at a page start, 0.3 s per length on CPU 2, built from `main` and from the change and run alternately, five rounds; `python -I summarize.py ab.txt` (medians). Before: `perf record` of the probe and of the C++ one (`cpp_probe.rs` of B92) at 2^10, 2^11, 2^12 and 2^15.
*   **Found** (before the change): at 2^11 and 2^15 the C++ library runs `Dif16` and `Dif8` (three and five passes over the data), ours `Dif4` (six and eight). Our `Dif16` at 2^11 took 5.1 us against the C++ one's 3.4 us: the first stage about 2,270 ns (C++ `fwdcore<2048, 1>` about 1,570), the middle stage about 2,250 ns (C++ `fwdcore<128, 16>` about 1,200), the last about 560 (C++ about 530). The C++ middle stage is a plain loop over `q` for each `p`; ours goes through tiles of eight values in arrays on the stack (D120). Also: our `Dif16` at 2^12 spends 27 of its 40 us in `radix16_last` (`s = 256`: 16 input streams and 16 output streams 4 KB apart, in one set of the L1 cache, as in D135); not changed here.
*   **Result:**
    
    `Dif16`
    
    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^8 | 400.5 | 388.5 | 0.97 |
    | 2^9 | 1189.9 | 1008.4 | 0.85 |
    | 2^10 | 2443.7 | 2074.0 | 0.85 |
    | 2^11 | 5103.8 | 4774.1 | 0.94 |
    | 2^12 | 40349.3 | 39864.2 | 0.99 |
    | 2^13 | 40689.0 | 40068.6 | 0.98 |
    | 2^14 | 80999.0 | 81352.6 | 1.00 |
    
    the default plan (`new`)
    
    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^8 | 369.6 | 365.7 | 0.99 |
    | 2^9 | 746.1 | 749.0 | 1.00 |
    | 2^10 | 1713.9 | 1710.5 | 1.00 |
    | 2^11 | 4020.1 | 4012.9 | 1.00 |
    | 2^12 | 8035.6 | 8010.0 | 1.00 |
    | 2^13 | 17829.4 | 17718.8 | 0.99 |
    | 2^14 | 39998.7 | 38576.4 | 0.96 |

*   **Reading:** `Dif16` takes 0.85x of its time at 2^9 and 2^10 and 0.94x at 2^11; from 2^12 the stage keeps the tiles and the times stay within noise. The default plans do not run the stage (`Dif16` is the default only at 2^7, a one-function transform, D138) and stay within noise (0.96x to 1.00x). Without the bound the plain loop took 2.4 times the tiled one's time at 2^13 and 2^15 (one pass, not saved): there the 16 input streams are 8 KB or more apart.
*   **Not claimed:** other machines; the inverse; a change of the default classes (our `Dif16` at 2^11 is still slower than our `Dif4`: 4,774 against 4,013 ns).


B94: the probe with a scratch_len() work space; Dif8 for ComplexFft::new at 2^15 (D145)
---------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 9df0ad4 against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b94/dif8_probe.rs` with the new offset argument `pad` (the work space a buffer of its own of `scratch_len()` values, as a caller allocates it, which `process` moves off the data's 4 KB grid, D124), `real_probe.rs` (forward, and the inverse with `PROBE_INV=1`) and `cpp_probe.rs` / `real_probe.rs cpp` for the C++ OTFFT (AVX2 backend, rc4), examples of `otfft-bench-core` not kept there, `Scale::None`, on CPU 2. (1) `pad.txt`: `main` against the C++ library, 2^6 to 2^17, 0.25 s per length, five rounds. (2) `ab.txt`: `main`, the change and the C++ library in turn, 0.3 s per case, seven rounds. `python -I summarize.py ab.txt pad.txt` (medians). Before: every class at 2^8 to 2^17 with the work space at 512 and at 2048 bytes off the grid, three rounds (not saved).
*   **Found:** the probe of B83 to B93 gave the transform a work space of exactly `len()` values right after the data, on its 4 KB grid, which no caller with a `scratch_len()` buffer gets. At 2^15 our `Dif8` took 95 us there, 87 to 93 us at 512 to 2048 bytes off the grid (the C++ library 87.4 us); with the work space off the grid `Dif8` was the fastest class at 2^15 (0.89x and 0.98x of the default `Dif4`), and `Dif4`, the default, at 2^10 to 2^14, 2^16 and 2^17. The real FFT's half plan, whose work space is the upper half of the output and so on the grid, was 1.15x to 1.16x slower at 2^16 with `Dif8` (seven rounds, first version of the change, not saved).
*   **Result** ((2), then (1)):
    | case | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |
    |--|--:|--:|--:|--:|--:|--:|
    | complex14 | 39772 | 39837 | 39754 | 1.00 | 1.00 | 1.00 |
    | complex15 | 100698 | 92269 | 84731 | 0.92 | 1.19 | 1.09 |
    | complex16 | 203007 | 206615 | 196170 | 1.02 | 1.03 | 1.05 |
    | realfwd16 | 127990 | 128618 | 121588 | 1.00 | 1.05 | 1.06 |
    | realinv16 | 139843 | 140018 | 125868 | 1.00 | 1.11 | 1.11 |
    
    | N | otfft-rs, ns | C++, ns | ratio |
    |--:|--:|--:|--:|
    | 2^6 | 59.4 | 58.6 | 1.01 |
    | 2^7 | 146.7 | 124.2 | 1.18 |
    | 2^8 | 359.9 | 298.7 | 1.20 |
    | 2^9 | 742.0 | 636.9 | 1.17 |
    | 2^10 | 1710.9 | 1590.1 | 1.08 |
    | 2^11 | 3997.9 | 3345.3 | 1.20 |
    | 2^12 | 7877.4 | 8607.3 | 0.92 |
    | 2^13 | 17554.5 | 18442.2 | 0.95 |
    | 2^14 | 39590.8 | 40057.8 | 0.99 |
    | 2^15 | 100437.0 | 81221.3 | 1.24 |
    | 2^16 | 195462.9 | 187627.9 | 1.04 |
    | 2^17 | 442383.5 | 495947.7 | 0.89 |

*   **Reading:** (1) with a `scratch_len()` work space the ratios to the C++ library are those of B92 within 0.03 at every length: the gaps of B92 are not an artefact of its placement. (2) `ComplexFft::new` at 2^15 takes 0.92x of its time (1.09x of the C++ time, was 1.19x); 2^14 and 2^16 and the real transform of 2^16, whose half plan keeps `Dif4`, stay within noise (1.00x to 1.02x).
*   **Not claimed:** other machines (on the i7-1165G7 the classes ranked differently before, D129); the complex inverse; plans from `with_tuning` without an entry for 2^15 (they keep `Dif4`).


B95: the twiddle setup of the middle radix-8 stage without bounds checks and branch (D146)
------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at d1598d4 against the change.
*   **Command:** `docs/benchmark-data/2026-12-20-ryzen3900x-b95/dif8_probe.rs` (the probe of B94, not kept in `examples/`) with the kernels `Dif8` and `new` and the work space `pad`, forward, `Scale::None`, 0.25 s per length on CPU 2, built from `main` and from the change and run alternately, five rounds; `python -I summarize.py ab.txt` (medians). Before: `perf stat` and `perf record -e instructions` of the probe and of `cpp_probe.rs` (B92) at 2^8, and our `Avx2Fma` stages (`PROBE_FMA=1`) at 2^7 to 2^11.
*   **Found** (before the change, 2^8, `Dif8`, per call): otfft-rs 1,548 cycles and 5,465 instructions, the C++ OTFFT 1,297 and 4,265, with about the same loads (1,156 against 1,067) and stores (626 against 613). By function, instructions: our first stage about 2,260 (C++ 1,930), the middle stage about 2,330 (C++ 1,660), the last about 720 (C++ 600). The middle stage at 2^8 has `s = 8`, so its inner loop (207 instructions for four butterflies) runs twice per `p`, and the setup of the eight twiddle factors of each `p` took about 205 instructions (reads with bounds checks, a branch for the inverse, 16 broadcasts, stored to the stack for the inner loop); the C++ stage reads its factors as seven ready vectors from a table per stage. Our `Avx2Fma` stages take 0.90x to 0.97x of the `Avx2` time there, still 1.15x to 1.2x of the C++ time, so FMA is not the main difference.
*   **Result:**
    
    `Dif8`
    
    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^8 | 356.2 | 357.3 | 1.00 |
    | 2^9 | 746.2 | 722.7 | 0.97 |
    | 2^10 | 1873.4 | 1868.1 | 1.00 |
    | 2^12 | 8663.7 | 8730.1 | 1.01 |
    | 2^14 | 43771.5 | 41183.1 | 0.94 |
    | 2^15 | 88653.9 | 87389.3 | 0.99 |
    | 2^16 | 218129.1 | 214717.0 | 0.98 |
    
    the default plan (`new`)
    
    | N | main, ns | change, ns | change / main |
    |--:|--:|--:|--:|
    | 2^8 | 375.7 | 360.0 | 0.96 |
    | 2^9 | 745.1 | 721.8 | 0.97 |
    | 2^10 | 1721.2 | 1724.5 | 1.00 |
    | 2^12 | 7977.1 | 7955.4 | 1.00 |
    | 2^14 | 38461.6 | 37746.9 | 0.98 |
    | 2^15 | 91314.2 | 90603.3 | 0.99 |
    | 2^16 | 195179.9 | 194521.1 | 1.00 |

*   **Reading:** `Dif8` and the default plan at 2^9 (a `Dif8` plan) take 0.97x of their time; the other lengths stay within noise (0.94x to 1.01x; the default plans at 2^8, 2^10 and from 2^12 do not run the stage, `Dif4`, so their 0.96x to 1.00x is noise). At 2^8 the stage is not faster: its setup still makes 16 broadcasts and keeps them on the stack.
*   **Not claimed:** other machines; the inverse (the same loop, its sign from the vector).


B96: a table of the factors of the stride-8 radix-8 stage, tried and dropped (D147)
-----------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 2ee2c55 against a prototype (not kept).
*   **Command:** the probe of B95 (`docs/benchmark-data/2026-12-20-ryzen3900x-b95/dif8_probe.rs`) with the kernel `Dif8` and the work space `pad`, forward, `Scale::None`, 0.3 s per length on CPU 2, built from `main` and from the prototype and run alternately, three rounds (output not saved); `perf stat -e cycles,instructions` and `perf record -e instructions` of both at 2^8.
*   **Prototype:** for `Dif8` plans with AVX2 from 128 to 1024 points, a table of the second stage's factors (stride 8) built with the plan, per `p` and `rr` the real part, the imaginary part and its negative each as four values (at most 12 KB), and a stage `radix8_mid_s8` that multiplies with these vectors from memory, with no setup per `p`. Same arithmetic: the bits and the tests of `tests/dft.rs` passed.
*   **Result** (ns, three rounds): 2^7 182.2 to 183.1 on `main` against 202.3 to 203.2 (1.11x); 2^8 357.3 to 360.8 against 360.4 to 361.7 (1.00x); 2^9 720.1 to 724.4 against 724.7 to 736.8 (1.01x); 2^10 1,863 to 2,012 against 1,841 to 1,871 (0.98x, noise). At 2^8, per call: 5,404 instructions and 1,557 cycles on `main`, 5,094 and 1,591 with the table; the stage itself about 2,220 against 1,980 instructions.
*   **Reading:** the table removes about 240 instructions per call at 2^8 and no cycles. Both libraries run about 3.3 to 3.5 instructions per cycle at 2^8 (C++ 4,265 instructions in 1,297 cycles), so the setup of B95 is not what limits the stage there: the remaining 1.2x at 2^7 to 2^9 is the floating-point work, which the C++ OTFFT does with fewer operations (fused multiply-add, and a radix-8 butterfly factored otherwise). Both change the bits against the scalar stages (D24).
*   **Not claimed:** other machines; a cause measured with port counters.


B97: the two-phase plan on threads, kept threads that spin and strips on a 64-byte line (D148)
----------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 2ee2c55 against the change (D148). C++ OTFFT `v11.6.0-rc4`, backend `avx2`.
*   **Commands:** the harnesses `docs/benchmark-data/2026-12-20-ryzen3900x-b97/thread_probe.rs` and `thread_one.rs`, built as examples of `otfft-bench-core` for the run and not kept there. `thread_probe LIB ROUNDS OUT.csv` times, per length and thread count, `ComplexFft::new(n).with_threads(t)`, the two-phase plan forced with `with_threads_from(t, 0)` and the C++ `complex_plan_threads(n, t)`, each the median of five runs of 0.05 s, `process` with `Vec` buffers (a `scratch_len()` work space), forward, `Scale::None`, unpinned; the order of the three rotates every round; the environment variables `LOGS` and `THREADS` choose the cells. `thread_one LIB rust|forced|cpp LOG2N THREADS SECONDS` runs one cell for `perf`; `ALIGN=a` puts both buffers `a` bytes past a 64-byte line and `TILE` chooses the class. The goal sweep is `goal_sweep.rs` of B82. Summaries: `python3 -I summarize.py threads.csv`, `ab.csv` and `sweep`.
*   **Before (`main`, three rounds, `threads.csv`):** the C++ plan runs its own two-phase transform here (from 2^18 on any number of threads, at 2^16 and 2^17 from 8), with the same tile shapes; ours took 1.15x to 1.72x of its time on several threads.

    | N | threads | with_threads, us | forced, us | C++, us | with_threads / C++ | forced / C++ |
    |--|--:|--:|--:|--:|--:|--:|
    | 2^16 | 1 | 208.8 | 478.8 | 200.9 | 1.04 | 2.38 |
    | 2^16 | 2 | 221.3 | 338.5 | 193.9 | 1.14 | 1.75 |
    | 2^16 | 3 | 206.7 | 277.8 | 188.9 | 1.09 | 1.47 |
    | 2^16 | 4 | 202.7 | 228.2 | 193.7 | 1.05 | 1.18 |
    | 2^16 | 6 | 186.0 | 184.3 | 193.6 | 0.96 | 0.95 |
    | 2^16 | 8 | 188.1 | 173.9 | 127.3 | 1.48 | 1.37 |
    | 2^16 | 12 | 163.4 | 166.3 | 124.1 | 1.32 | 1.34 |
    | 2^16 | 24 | 229.6 | 229.8 | 133.7 | 1.72 | 1.72 |
    | 2^17 | 1 | 466.1 | 1009.8 | 514.6 | 0.91 | 1.96 |
    | 2^17 | 2 | 441.6 | 948.1 | 404.4 | 1.09 | 2.34 |
    | 2^17 | 3 | 441.1 | 725.1 | 413.9 | 1.07 | 1.75 |
    | 2^17 | 4 | 432.2 | 603.9 | 426.0 | 1.01 | 1.42 |
    | 2^17 | 6 | 520.9 | 496.9 | 422.3 | 1.23 | 1.18 |
    | 2^17 | 8 | 449.4 | 438.2 | 340.7 | 1.32 | 1.29 |
    | 2^17 | 12 | 431.9 | 431.7 | 349.8 | 1.23 | 1.23 |
    | 2^17 | 24 | 471.7 | 470.5 | 8096.8 | 0.06 | 0.06 |
    | 2^18 | 1 | 1032.8 | 2154.2 | 1607.0 | 0.64 | 1.34 |
    | 2^18 | 2 | 1013.7 | 1374.9 | 1035.5 | 0.98 | 1.33 |
    | 2^18 | 3 | 1030.5 | 1042.1 | 786.1 | 1.31 | 1.33 |
    | 2^18 | 4 | 896.4 | 892.3 | 605.2 | 1.48 | 1.47 |
    | 2^18 | 6 | 629.8 | 634.6 | 468.9 | 1.34 | 1.35 |
    | 2^18 | 8 | 568.5 | 573.4 | 408.9 | 1.39 | 1.40 |
    | 2^18 | 12 | 528.9 | 526.4 | 424.2 | 1.25 | 1.24 |
    | 2^18 | 24 | 618.1 | 618.6 | 535.9 | 1.15 | 1.15 |

*   **Profile** (`perf record`, 2^18 on 2 threads, `thread_one`): 42% of our cycles in `memmove`, the copies of 4 values (64 bytes) of the gather and scatter, a call each because `c` is known only at run time; as arrays (`copy_piece`) 0.93x of the time (1,304 to 1,207 us), the cycles of the strided rows' cache misses now in the closure. Moving the data then costs 815 thread-us against 836 in the C++ `Pass::run`; the tile transforms about 409 against 286. Tiles of `Dif8` (the C++ class) or `Dif16` instead of `Dif4` were not faster (2^16 to 2^18 on 2 and 8 threads, two rounds: `Dif8` 0.92x to 1.35x of `Dif4`'s time, `Dif16` 1.01x to 1.27x).
*   **Waiting** (`perf stat`, 2^16 on 8 threads, 2 s): 185,897 context switches on `main` (about 15 per call: 7 threads asleep on the condition variable between calls and again at the `std::sync::Barrier` between the phases), 13.1 s of CPU time; the C++ library 62 switches and 16.0 s. With the waits spinning for up to 50 us first: 222 switches and 16.0 s; 139 to 149 us per call against 161 before.
*   **Placement** (`thread_one`, `forced`, one run of 0.5 s each): buffers on a 64-byte line against `Vec` buffers (16 bytes past one) on 8 and 12 threads: 2^16 127.5 and 112.8 us against 147.7 and 140.3, 2^18 448.9 and 405.6 against 540.0 and 488.3; 16 bytes past a line as slow as the `Vec` buffers. With the strips started on a line (D148) every placement runs at the fast time (2^16 on 8 threads 123.0 to 129.6 us, 2^18 on 12 threads 407.1 to 416.6 us, one outlier 493.5). At 2^20 on 2 and 3 threads rows on a line were slower (two rounds, 0.7 s each: 7,068 to 7,247 us against 5,517 to 5,614 16 bytes past a line, and 4,380 to 4,396 against 3,925 to 3,966); on 4 threads faster (2,996 to 3,026 against 3,152 to 3,163); 2^19 on 2 to 4 threads within 0.05 either way. Hence the share rule (`LINE_MAX_SHARE`, 2^18 values per thread).
*   **Result** (complex forward, four rounds alternating builds of `main` and the change, `ab.csv`; 2^16 and 2^17 on 2 to 4 threads run the plain plan, as before, so their 0.97 to 1.04 is the probe's noise):

    | N | threads | main, us | change, us | C++, us | change / main | main / C++ | change / C++ |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | 2^16 | 2 | 213 | 207 | 183 | 0.97 | 1.17 | 1.13 |
    | 2^16 | 3 | 197 | 199 | 189 | 1.01 | 1.05 | 1.05 |
    | 2^16 | 4 | 200 | 209 | 187 | 1.04 | 1.07 | 1.12 |
    | 2^16 | 6 | 164 | 138 | 183 | 0.84 | 0.89 | 0.75 |
    | 2^16 | 8 | 169 | 121 | 131 | 0.72 | 1.29 | 0.93 |
    | 2^16 | 12 | 169 | 112 | 124 | 0.66 | 1.36 | 0.90 |
    | 2^16 | 24 | 227 | 126 | 142 | 0.55 | 1.60 | 0.89 |
    | 2^17 | 2 | 451 | 468 | 413 | 1.04 | 1.09 | 1.13 |
    | 2^17 | 3 | 459 | 446 | 414 | 0.97 | 1.11 | 1.08 |
    | 2^17 | 4 | 437 | 436 | 421 | 1.00 | 1.04 | 1.04 |
    | 2^17 | 6 | 474 | 429 | 429 | 0.90 | 1.10 | 1.00 |
    | 2^17 | 8 | 478 | 391 | 326 | 0.82 | 1.46 | 1.20 |
    | 2^17 | 12 | 437 | 385 | 323 | 0.88 | 1.35 | 1.19 |
    | 2^17 | 24 | 450 | 368 | 859 | 0.82 | 0.52 | 0.43 |
    | 2^18 | 2 | 1030 | 963 | 1134 | 0.94 | 0.91 | 0.85 |
    | 2^18 | 3 | 995 | 868 | 776 | 0.87 | 1.28 | 1.12 |
    | 2^18 | 4 | 823 | 711 | 612 | 0.86 | 1.35 | 1.16 |
    | 2^18 | 6 | 635 | 524 | 479 | 0.82 | 1.33 | 1.09 |
    | 2^18 | 8 | 561 | 453 | 511 | 0.81 | 1.10 | 0.89 |
    | 2^18 | 12 | 514 | 399 | 408 | 0.78 | 1.26 | 0.98 |
    | 2^18 | 24 | 612 | 409 | 1110 | 0.67 | 0.55 | 0.37 |
    | 2^19 | 2 | 2557 | 2596 | 2554 | 1.02 | 1.00 | 1.02 |
    | 2^19 | 3 | 2122 | 2155 | 1892 | 1.02 | 1.12 | 1.14 |
    | 2^19 | 4 | 1893 | 1877 | 1544 | 0.99 | 1.23 | 1.22 |
    | 2^19 | 6 | 1653 | 1618 | 1243 | 0.98 | 1.33 | 1.30 |
    | 2^19 | 8 | 1502 | 1474 | 1270 | 0.98 | 1.18 | 1.16 |
    | 2^19 | 12 | 1451 | 1426 | 1340 | 0.98 | 1.08 | 1.06 |
    | 2^19 | 24 | 1594 | 1585 | 1384 | 0.99 | 1.15 | 1.15 |
    | 2^20 | 2 | 5297 | 5226 | 5791 | 0.99 | 0.91 | 0.90 |
    | 2^20 | 3 | 3948 | 3612 | 3647 | 0.91 | 1.08 | 0.99 |
    | 2^20 | 4 | 2676 | 2749 | 3017 | 1.03 | 0.89 | 0.91 |
    | 2^20 | 6 | 2218 | 2277 | 2190 | 1.03 | 1.01 | 1.04 |
    | 2^20 | 8 | 1673 | 1730 | 1800 | 1.03 | 0.93 | 0.96 |
    | 2^20 | 12 | 1545 | 1526 | 1954 | 0.99 | 0.79 | 0.78 |
    | 2^20 | 24 | 1753 | 1739 | 3050 | 0.99 | 0.57 | 0.57 |
    | 2^21 | 2 | 13112 | 12608 | 13023 | 0.96 | 1.01 | 0.97 |
    | 2^21 | 3 | 9381 | 9082 | 8948 | 0.97 | 1.05 | 1.01 |
    | 2^21 | 4 | 8318 | 7836 | 8085 | 0.94 | 1.03 | 0.97 |
    | 2^21 | 6 | 6999 | 6595 | 6167 | 0.94 | 1.13 | 1.07 |
    | 2^21 | 8 | 6485 | 6049 | 6318 | 0.93 | 1.03 | 0.96 |
    | 2^21 | 12 | 5887 | 5561 | 5903 | 0.94 | 1.00 | 0.94 |
    | 2^21 | 24 | 5931 | 5730 | 5878 | 0.97 | 1.01 | 0.97 |
    | 2^22 | 2 | 37317 | 32918 | 26329 | 0.88 | 1.42 | 1.25 |
    | 2^22 | 3 | 25646 | 22976 | 18759 | 0.90 | 1.37 | 1.22 |
    | 2^22 | 4 | 20303 | 18207 | 15950 | 0.90 | 1.27 | 1.14 |
    | 2^22 | 6 | 15684 | 14311 | 12438 | 0.91 | 1.26 | 1.15 |
    | 2^22 | 8 | 13600 | 12544 | 11738 | 0.92 | 1.16 | 1.07 |
    | 2^22 | 12 | 11830 | 11180 | 11977 | 0.95 | 0.99 | 0.93 |
    | 2^22 | 24 | 11965 | 11360 | 11338 | 0.95 | 1.06 | 1.00 |

*   **Goal sweep** (two rounds of each build, alternated; change / `main`, in brackets change / C++; the real FFT runs threads from 2^18):

    complex fwd: change / main (change / C++)

    | N | 4 threads | 12 threads | 24 threads |
    |--|--:|--:|--:|
    | 2^16 | 1.00 (1.09) | 0.85 (0.99) | 0.52 (0.89) |
    | 2^17 | 1.03 (1.14) | 0.77 (1.06) | 0.78 (1.03) |
    | 2^18 | 0.92 (1.04) | 0.72 (0.97) | 0.58 (0.93) |
    | 2^19 | 0.98 (1.09) | 0.97 (1.11) | 0.95 (0.36) |
    | 2^20 | 1.03 (1.09) | 1.01 (1.00) | 0.84 (0.94) |
    | 2^21 | 0.95 (1.01) | 0.92 (0.92) | 0.97 (1.06) |
    | 2^22 | 0.89 (1.14) | 0.93 (0.91) | 0.95 (1.05) |

    complex inv: change / main (change / C++)

    | N | 4 threads | 12 threads | 24 threads |
    |--|--:|--:|--:|
    | 2^16 | 1.00 (1.11) | 0.73 (0.97) | 0.60 (0.94) |
    | 2^17 | 1.06 (1.14) | 0.86 (1.07) | 0.81 (1.00) |
    | 2^18 | 0.89 (1.11) | 0.76 (0.95) | 0.63 (0.95) |
    | 2^19 | 0.98 (1.20) | 0.99 (1.04) | 0.97 (1.16) |
    | 2^20 | 0.98 (0.98) | 0.85 (0.81) | 0.80 (0.96) |
    | 2^21 | 0.95 (1.04) | 1.04 (1.09) | 0.95 (1.00) |
    | 2^22 | 0.88 (1.16) | 0.94 (0.98) | 0.95 (1.05) |

    real fwd: change / main (change / C++)

    | N | 4 threads | 12 threads | 24 threads |
    |--|--:|--:|--:|
    | 2^16 | 0.96 (1.04) | 1.04 (1.11) | 1.00 (1.05) |
    | 2^17 | 1.00 (1.00) | 0.99 (0.96) | 0.99 (1.00) |
    | 2^18 | 0.97 (0.97) | 0.86 (0.79) | 0.97 (0.87) |
    | 2^19 | 0.93 (1.06) | 0.90 (0.94) | 0.86 (1.05) |
    | 2^20 | 1.00 (1.01) | 0.97 (0.99) | 0.90 (1.20) |
    | 2^21 | 1.01 (1.00) | 0.89 (0.87) | 0.76 (1.05) |
    | 2^22 | 0.97 (1.02) | 0.97 (0.95) | 1.03 (1.01) |

    real inv: change / main (change / C++)

    | N | 4 threads | 12 threads | 24 threads |
    |--|--:|--:|--:|
    | 2^16 | 1.05 (1.16) | 1.00 (1.13) | 1.05 (1.17) |
    | 2^17 | 0.94 (1.03) | 1.01 (1.01) | 0.98 (1.06) |
    | 2^18 | 1.01 (1.05) | 0.76 (0.74) | 0.83 (0.88) |
    | 2^19 | 0.85 (0.78) | 0.87 (0.56) | 0.69 (0.55) |
    | 2^20 | 0.96 (0.90) | 0.93 (0.97) | 0.96 (1.18) |
    | 2^21 | 0.92 (0.80) | 1.00 (0.84) | 0.95 (1.00) |
    | 2^22 | 0.98 (0.98) | 1.02 (0.90) | 0.95 (0.92) |

*   **Reading:** the two-phase plan on several threads takes 0.55x to 0.90x of its time at 2^16 to 2^18 (from 6 threads at 2^16 and 2^17, from 3 at 2^18), 0.98x to 1.03x at 2^19 and 2^20 (0.91x at 2^20 on 3 threads), and 0.88x to 0.97x at 2^21 and 2^22. Against the C++ library at 2^16 to 2^18 from 8 threads: 0.89x to 1.20x, before 1.10x to 1.60x (without 2^17 and 2^18 on 24 threads, where the C++ times are outliers: 859 and 1,110 us in this run, 8,097 and 536 us in the first, with single rounds of up to 8,838 us). The goal sweep shows no loss beyond its noise; the threaded real FFT gains at several lengths (0.69x to 0.90x), with two rounds a cell. At 2^16 on 4 threads the forced two-phase plan takes 0.91x of the plain plan's time (`min_threads` is 6 there); not changed here.
*   **Not claimed:** other machines; the cost of the spin in CPU time when a plan is called rarely (each kept thread spins up to 50 us after a call before it sleeps); the inverse except in the goal sweep.

B98: the fewest threads at 2^16 and 2^17 after D148 (D149)
----------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at 6239506 (with D148).
*   **Commands:** `thread_probe.rs` of B97 (copied to `docs/benchmark-data/2026-12-20-ryzen3900x-b98/`), `LOGS="15 16 17" THREADS="3 4 5 6 8 12 24" thread_probe libotfft_c.so 5 threads.csv`; the real FFT with `docs/benchmark-data/2026-12-20-ryzen3900x-b98/real_threads_probe.rs` (`real_threads_probe 18 "4 5 6" 5`: `RealFft::new(2^18).with_threads(t)` against `with_threads_from(t, 0)`, median of five runs of 0.05 s, forward `Scale::None`, inverse in place with `Scale::Length`, five rounds); after the change `LOGS="16 17" THREADS="4 5" thread_probe libotfft_c.so 3 after.csv`. Built as examples of `otfft-bench-core` for the run and not kept there. Summary: `python3 -I summarize.py`.
*   **Result** (median of the rounds; "rounds forced faster": the rounds in which the forced two-phase plan beat the plan of `with_threads`):

    | N | threads | with_threads, us | forced two-phase, us | C++, us | forced / with_threads | rounds forced faster |
    |--|--:|--:|--:|--:|--:|--:|
    | 2^15 | 3 | 97.9 | 175.7 | 81.3 | 1.80 | 0/5 |
    | 2^15 | 4 | 98.3 | 142.1 | 81.3 | 1.45 | 0/5 |
    | 2^15 | 5 | 100.1 | 130.6 | 82.3 | 1.31 | 0/5 |
    | 2^15 | 6 | 98.0 | 120.1 | 80.8 | 1.22 | 0/5 |
    | 2^15 | 8 | 103.6 | 103.8 | 84.3 | 1.00 | 2/5 |
    | 2^15 | 12 | 102.8 | 96.6 | 82.2 | 0.94 | 5/5 |
    | 2^15 | 24 | 102.6 | 109.1 | 82.0 | 1.06 | 0/5 |
    | 2^16 | 3 | 213.1 | 222.0 | 186.7 | 1.04 | 0/5 |
    | 2^16 | 4 | 204.6 | 191.6 | 186.2 | 0.94 | 5/5 |
    | 2^16 | 5 | 217.0 | 150.3 | 187.9 | 0.69 | 5/5 |
    | 2^16 | 6 | 139.4 | 138.9 | 186.6 | 1.00 | 3/5 |
    | 2^16 | 8 | 120.8 | 120.9 | 121.9 | 1.00 | 2/5 |
    | 2^16 | 12 | 112.1 | 113.2 | 107.5 | 1.01 | 3/5 |
    | 2^16 | 24 | 128.4 | 124.4 | 182.7 | 0.97 | 3/5 |
    | 2^17 | 3 | 479.6 | 651.3 | 419.3 | 1.36 | 0/5 |
    | 2^17 | 4 | 478.0 | 544.1 | 420.6 | 1.14 | 0/5 |
    | 2^17 | 5 | 485.1 | 463.0 | 423.8 | 0.95 | 4/5 |
    | 2^17 | 6 | 421.9 | 420.7 | 422.5 | 1.00 | 3/5 |
    | 2^17 | 8 | 388.2 | 390.2 | 323.8 | 1.01 | 3/5 |
    | 2^17 | 12 | 369.0 | 363.7 | 319.1 | 0.99 | 4/5 |
    | 2^17 | 24 | 369.2 | 368.6 | 627.7 | 1.00 | 1/5 |

    | real 2^18 | threads | with_threads, us | forced two-phase, us | forced / with_threads | rounds forced faster |
    |--|--:|--:|--:|--:|--:|
    | fwd | 4 | 537.9 | 558.5 | 1.04 | 0/5 |
    | inv | 4 | 590.9 | 701.2 | 1.19 | 0/5 |
    | fwd | 5 | 519.5 | 510.1 | 0.98 | 4/5 |
    | inv | 5 | 567.0 | 628.4 | 1.11 | 0/5 |
    | fwd | 6 | 513.6 | 514.6 | 1.00 | 2/5 |
    | inv | 6 | 578.0 | 578.0 | 1.00 | 2/5 |

    | after | threads | with_threads, us | forced two-phase, us | C++, us |
    |--|--:|--:|--:|--:|
    | 2^16 | 4 | 185.0 | 187.1 | 190.4 |
    | 2^16 | 5 | 155.4 | 154.9 | 185.8 |
    | 2^17 | 4 | 475.3 | 544.2 | 413.9 |
    | 2^17 | 5 | 471.4 | 470.3 | 404.8 |

*   **Reading:** with the pool and placement of D148 the two-phase plan is faster than the plain plan at 2^16 from 4 threads (0.94x on 4, 0.69x on 5, every round) and at 2^17 from 5 (0.95x, 4 of 5 rounds); with fewer it stays slower (1.04x at 2^16 on 3, 1.14x at 2^17 on 4). At 2^15 it pays only on 12 threads (0.94x) and loses on 24 (1.06x), so `THREADS_MIN_LEN` stays 2^16. The real FFT of 2^18 on 5 threads with a two-phase half plan takes 0.98x of the time forward and 1.11x inverse (no round faster), so it keeps 6. After the change `with_threads` takes 0.84x of the C++ time at 2^16 on 5 threads and 0.97x on 4.
*   **Not claimed:** other machines; 2^17 on 5 threads is a small gain (0.95x).

B99: the two-phase transform at 2^19 on 4 threads, phase by phase against the C++ OTFFT (no change)
---------------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82; `main` at eb95738, with temporary instrumentation that is not kept (see the header of `docs/benchmark-data/2026-12-20-ryzen3900x-b99/thread_one.rs`). The C++ side is `docs/benchmark-data/2026-12-20-ryzen3900x-b99/phase.cpp`: `Pass<19, 10, 4, false>::run` of `otfft_twophase.h` (DEWETRON `origin/master` at 990a1c8) copied with a switch that skips one phase and a timer on thread 0, built with the AVX2 backend's flags of B85 and `-Isrc -Iinc`; run as `OMP_NUM_THREADS=4 phase 19 PHASE SECONDS`.
*   **Question:** why 2^19 on 4 to 6 threads stays at 1.16x to 1.30x of the C++ time after D148 (B97).
*   **Shapes** (`OTFFT_SHAPE`, three rounds of 0.5 s on 4, 6 and 8 threads): every shape from `(2^9, 4)` to `(2^10, 16)` took 1.2x to 1.4x of the C++ time; the default `(2^9, 16)` is among the fastest (1,978 to 2,032 us on 4 threads, C++ 1,586 to 1,642). The C++ shape `(2^10, 4)` took 2,182 to 2,338 us. Tiles of `Dif8` and `Dif16` were 1.03x to 1.25x of `Dif4`'s time.
*   **Phases** (`(2^10, 4)` in both, 4 threads, buffers on a 64-byte line, two runs of 1 s): phase 1 alone 499 to 518 us against 620 to 637 for the C++ pass, phase 2 alone 565 to 608 against 566 to 578. In a full run the C++ phases take about 800 and 750 us (thread 0's split, 1,549 to 1,578 us a call); ours about 820 to 960 and 730 to 990 (per-thread times; 2,049 to 2,218 us a call). The threads start within 13 us of the call and leave the barrier within about 40 us of the last arrival.
*   **Cache fills per call** (`ls_refills_from_sys`, 1.5 s each):

    | run | time, us | from L3 | from DRAM |
    |--|--:|--:|--:|
    | C++, full | 1,578 | 328k | 42k |
    | otfft-rs `(2^10, 4)`, full | 2,105 | 200k | 130k |
    | C++, phase 1 alone | 627 | 229k | 7k |
    | otfft-rs, phase 1 alone | 496 | 224k | 1k |
    | C++, phase 2 alone | 569 | 137k | 0k |
    | otfft-rs, phase 2 alone | 573 | 135k | 1k |

    Sampling the DRAM fills (`perf record -e ls_refills_from_sys.ls_mabresp_lcl_dram`) puts 91% of ours in the gather and scatter copies of the closure, on the 64-byte pieces of the strided rows (the stores and their loads), and 8.5% in phase 2's reads of `y`.
*   **Ruled out, each measured:** the thread placement (both restricted to one CPU in each of four L3 groups: C++ 1,545 to 1,563 us, ours 1,922 to 1,936; the C++ pass with OpenMP places one per L3 group 1,562 to 1,576, unpinned 1,535 to 1,555); our caller thread moving (the same); the work space off the 4 KB grid (a scratch buffer of exactly `n` values: the same time); page faults (105 per call at 2^19 against 6.8 for the C++ library, from the tiles allocated per call; tiles kept per thread: 9 per call, the same time and DRAM fills); the copies as calls of `memmove` (pieces of 8 and 16 copied as arrays: 2^19 the same, 2^20 slower); TLB misses (the C++ library has more, 513 million against 205 million in 2 s). Built for the machine (`-C target-cpu=native`), `(2^10, 4)` took about 1,960 us instead of 2,200, the default shape the same, and the DRAM fills did not fall.
*   **Also seen:** on one die (CPUs 0, 1, 3, 4) ours took 1,748 us with 85k DRAM fills, the C++ pass 1,566 us with 67k; the C++ pass does not depend on how the threads are spread, ours does. The C++ pass with tiles allocated per call, as ours did, took 5,833 us on four L3 groups and 1,925 on one die (cause not looked into).
*   **Reading:** each phase alone is as fast as the C++ one or faster; run one after the other, ours read about three times as many lines from DRAM, at the stores of the strided copies, where the C++ pass finds them in an L3. Why is not found; the order and the split of the work over the threads are the same in both.
*   **Not claimed:** a cause; other lengths; other machines. Single runs unless a range is given.


B100: tight strided copies in the two-phase transform, and strips of 4 at 2^19 on threads again (D150)
------------------------------------------------------------------------------------------------------
*   **Machine and compiler:** as B82 (Ryzen 9 3900X, rustc 1.100.0, the C++ OTFFT v11.6.0-rc4 with its AVX2 backend); `main` at 96304d0. Data, probes and `summarize.py` are in `docs/benchmark-data/2026-12-20-ryzen3900x-b100/`. `phase.cpp` is B99's C++ pass harness, `copy_pass.rs` a copy-only two-phase pass without otfft-rs, `thread_one.rs` one cell of `thread_probe.rs` in a loop; none needs a hook in the library.
*   **Question:** B99 found that each phase of 2^19 on 4 threads is as fast as the C++ one alone but the whole call takes about 1.3x its time, with more DRAM reads at the strided copies. This entry narrows it down by making our pass more like the C++ one, step by step.
*   **Bisection** (2^19, 4 threads, `(2^10, 4)` in both; one run of 1 to 2 s each with `perf stat` unless a range is given):
    *   Both passes with the tile transforms and twiddles skipped (copies only): ours about 1,830 us and 17 M instructions a call, the C++ pass about 1,400 us; `copy_pass.rs`, the same copies in a plain Rust loop, about 1,400 us and 8.2 M instructions. So the gap is in the copies alone, and the copies are not slow because they are Rust.
    *   Our copy loops (`chunks_exact` over slices, a branch for a strip that wraps, bounds checks, values spilled to the stack) run about 20 more instructions for each 64-byte piece than the plain loop. With 4 values a piece that is about as much work as the copy itself, so fewer loads and stores are in flight at once, and more of the strided lines are still being fetched from DRAM when the next phase wants them.
    *   The DRAM counters were no reliable guide: `copy_pass.rs` alone read 39k to 129k lines from DRAM a call over repeated runs at the same speed. Instructions and time were.
    *   Ruled out again on the way, each measured with the copies-only pass: the pool against scoped threads, the spinning barrier against a sleeping one, tiles kept against fresh ones, pinning the threads, the work-space offset.
*   **Change:** the gather in phase 1 and the stores of both phases copy whole strips of 4, 8 or 16 values with `copy_rows`, a loop of a few instructions a piece (`ptr::copy_nonoverlapping` of a fixed width), where the rows start on a 64-byte line. With that, the C++ library's shape `(2^10, 4)` is fastest at 2^19 on 2 to 24 threads again (three rounds of every shape from `(2^9, 4)` to `(2^10, 16)`), so 2^19 on threads goes back to it.
*   **Where the tight copies lose:** where the rows do not start on a line (one thread below 2^21, more than `LINE_MAX_SHARE` values a thread), 2^19 on one thread took 1.36x and 2^20 on 1 to 3 threads 1.10x to 1.35x of `main`'s time; those keep the copies of slices. Pieces of 8 and 16 values on more threads than cores lost too, at 2^20 (the only length with strips of 8 on threads), five rounds of 0.5 s alternating `main`, tight copies of every width and tight copies of 4 only (`wide20.csv`):

    | 2^20, threads | main, us | every width, us | only 4, us | every width / main | only 4 / main |
    |--:|--:|--:|--:|--:|--:|
    | 12 | 1,574 | 1,426 | 1,507 | 0.91 | 0.96 |
    | 16 | 1,909 | 2,108 | 2,011 | 1.10 | 1.05 |
    | 20 | 1,673 | 1,786 | 1,672 | 1.07 | 1.00 |
    | 24 | 1,778 | 1,865 | 1,740 | 1.05 | 0.98 |

    So pieces of 8 and 16 are copied tight only up to one thread per core (`affinity::cores`). With that rule, five rounds of 0.5 s against `main` (`rule.csv`): 2^20 on 8 and 12 threads 0.93x, 16 threads 0.97x, 20 and 24 threads 1.00x and 1.01x (the code they run is `main`'s); 2^19 on 4 threads 0.88x, on 24 threads 0.82x. All rounds faster at 2^19 and at 2^20 up to 12 threads.
*   **Result:** four rounds alternating `main` and the change, `thread_probe.rs` with `with_threads(t)`, otfft-rs time in us (median), forward, `Scale::None`, unpinned:

    | N | threads | main, us | change, us | C++, us | change / main | main / C++ | change / C++ |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | 2^16 | 1 | 215 | 208 | 187 | 0.97 | 1.15 | 1.11 |
    | 2^16 | 2 | 196 | 210 | 182 | 1.07 | 1.07 | 1.15 |
    | 2^16 | 3 | 194 | 207 | 182 | 1.06 | 1.07 | 1.13 |
    | 2^16 | 4 | 183 | 178 | 185 | 0.97 | 0.99 | 0.96 |
    | 2^16 | 6 | 139 | 130 | 184 | 0.94 | 0.76 | 0.71 |
    | 2^16 | 8 | 124 | 113 | 129 | 0.91 | 0.96 | 0.87 |
    | 2^16 | 12 | 120 | 105 | 118 | 0.88 | 1.01 | 0.89 |
    | 2^16 | 16 | 127 | 117 | 116 | 0.92 | 1.10 | 1.01 |
    | 2^16 | 24 | 125 | 120 | 150 | 0.96 | 0.83 | 0.80 |
    | 2^17 | 1 | 429 | 444 | 502 | 1.03 | 0.85 | 0.88 |
    | 2^17 | 2 | 478 | 438 | 403 | 0.92 | 1.19 | 1.09 |
    | 2^17 | 3 | 467 | 418 | 404 | 0.90 | 1.16 | 1.04 |
    | 2^17 | 4 | 418 | 421 | 405 | 1.01 | 1.03 | 1.04 |
    | 2^17 | 6 | 424 | 372 | 422 | 0.88 | 1.00 | 0.88 |
    | 2^17 | 8 | 390 | 348 | 344 | 0.89 | 1.13 | 1.01 |
    | 2^17 | 12 | 366 | 338 | 330 | 0.92 | 1.11 | 1.02 |
    | 2^17 | 16 | 376 | 363 | 337 | 0.97 | 1.11 | 1.08 |
    | 2^17 | 24 | 366 | 353 | 442 | 0.96 | 0.83 | 0.80 |
    | 2^18 | 1 | 1005 | 1005 | 1593 | 1.00 | 0.63 | 0.63 |
    | 2^18 | 2 | 974 | 1013 | 1148 | 1.04 | 0.85 | 0.88 |
    | 2^18 | 3 | 863 | 754 | 807 | 0.87 | 1.07 | 0.93 |
    | 2^18 | 4 | 701 | 606 | 632 | 0.87 | 1.11 | 0.96 |
    | 2^18 | 6 | 512 | 456 | 493 | 0.89 | 1.04 | 0.92 |
    | 2^18 | 8 | 449 | 388 | 458 | 0.86 | 0.98 | 0.85 |
    | 2^18 | 12 | 411 | 356 | 411 | 0.87 | 1.00 | 0.86 |
    | 2^18 | 16 | 403 | 374 | 390 | 0.93 | 1.03 | 0.96 |
    | 2^18 | 24 | 386 | 364 | 569 | 0.94 | 0.68 | 0.64 |
    | 2^19 | 1 | 3857 | 4060 | 4483 | 1.05 | 0.86 | 0.91 |
    | 2^19 | 2 | 2602 | 2364 | 2547 | 0.91 | 1.02 | 0.93 |
    | 2^19 | 3 | 2110 | 1989 | 1857 | 0.94 | 1.14 | 1.07 |
    | 2^19 | 4 | 1856 | 1705 | 1534 | 0.92 | 1.21 | 1.11 |
    | 2^19 | 6 | 1614 | 1360 | 1254 | 0.84 | 1.29 | 1.08 |
    | 2^19 | 8 | 1463 | 1248 | 1315 | 0.85 | 1.11 | 0.95 |
    | 2^19 | 12 | 1439 | 1221 | 1310 | 0.85 | 1.10 | 0.93 |
    | 2^19 | 16 | 1479 | 1310 | 1269 | 0.89 | 1.17 | 1.03 |
    | 2^19 | 24 | 1538 | 1324 | 1987 | 0.86 | 0.77 | 0.67 |
    | 2^20 | 1 | 10792 | 10850 | 9241 | 1.01 | 1.17 | 1.17 |
    | 2^20 | 2 | 5259 | 5291 | 5663 | 1.01 | 0.93 | 0.93 |
    | 2^20 | 3 | 3618 | 3638 | 3631 | 1.01 | 1.00 | 1.00 |
    | 2^20 | 4 | 2682 | 2498 | 2956 | 0.93 | 0.91 | 0.85 |
    | 2^20 | 6 | 2271 | 2083 | 2303 | 0.92 | 0.99 | 0.90 |
    | 2^20 | 8 | 1671 | 1585 | 2603 | 0.95 | 0.64 | 0.61 |
    | 2^20 | 12 | 1576 | 1417 | 2067 | 0.90 | 0.76 | 0.69 |
    | 2^20 | 16 | 1905 | 1914 | 1726 | 1.00 | 1.10 | 1.11 |
    | 2^20 | 24 | 1722 | 1798 | 2707 | 1.04 | 0.64 | 0.66 |
    | 2^21 | 1 | 18526 | 17976 | 20083 | 0.97 | 0.92 | 0.90 |
    | 2^21 | 2 | 12999 | 12378 | 12162 | 0.95 | 1.07 | 1.02 |
    | 2^21 | 3 | 9079 | 8877 | 8679 | 0.98 | 1.05 | 1.02 |
    | 2^21 | 4 | 7857 | 7467 | 7682 | 0.95 | 1.02 | 0.97 |
    | 2^21 | 6 | 6596 | 6189 | 6026 | 0.94 | 1.09 | 1.03 |
    | 2^21 | 8 | 6071 | 5756 | 7000 | 0.95 | 0.87 | 0.82 |
    | 2^21 | 12 | 5600 | 5350 | 5870 | 0.96 | 0.95 | 0.91 |
    | 2^21 | 16 | 6179 | 5998 | 5561 | 0.97 | 1.11 | 1.08 |
    | 2^21 | 24 | 5721 | 5456 | 5836 | 0.95 | 0.98 | 0.93 |
    | 2^22 | 1 | 42230 | 40475 | 41798 | 0.96 | 1.01 | 0.97 |
    | 2^22 | 2 | 33206 | 29116 | 25751 | 0.88 | 1.29 | 1.13 |
    | 2^22 | 3 | 22983 | 20161 | 18259 | 0.88 | 1.26 | 1.10 |
    | 2^22 | 4 | 18102 | 16132 | 15983 | 0.89 | 1.13 | 1.01 |
    | 2^22 | 6 | 14257 | 12808 | 12386 | 0.90 | 1.15 | 1.03 |
    | 2^22 | 8 | 12488 | 11572 | 14140 | 0.93 | 0.88 | 0.82 |
    | 2^22 | 12 | 11200 | 10805 | 11950 | 0.96 | 0.94 | 0.90 |
    | 2^22 | 16 | 13285 | 12538 | 11178 | 0.94 | 1.19 | 1.12 |
    | 2^22 | 24 | 11480 | 11504 | 11412 | 1.00 | 1.01 | 1.01 |

    The cells where the change cannot act are within the noise of the run: the plain plans (2^16 on 1 to 3 threads, 2^17 on 1, 2^18 on 1 and 2, 2^19 on 1; 0.97x to 1.07x) and 2^20 on 16 and 24 threads (1.00x, 1.04x). Elsewhere 0.84x to 0.95x at 2^19, 0.86x to 0.94x at 2^18 from 3 threads, 0.88x to 0.96x at 2^22 from 2 threads.
*   **Against the C++ library** (same table): 2^19 on 4 and 6 threads 1.11x and 1.08x (1.21x and 1.29x before); 2^19 on 2, 8, 12 threads 0.93x to 0.95x, on 3 and 16 threads 1.07x and 1.03x. Still above 1.1x: 2^22 on 2, 3 and 16 threads (1.10x to 1.13x), 2^16 on 1 to 3 threads (the plain plan, 1.11x to 1.15x), 2^20 on 1 and 16 threads (1.17x, 1.11x).
*   **Not claimed:** other machines; the inverse; that fewer instructions a piece is the whole cause at other lengths (only 2^19 on 4 threads was bisected).


B101: tight streamed stores in the two-phase transform from 2^21 (D151)
-----------------------------------------------------------------------
*   **Machine and compiler:** as B82 (Ryzen 9 3900X, rustc 1.100.0, the C++ OTFFT v11.6.0-rc4 with its AVX2 backend); `main` at 3f815e0. Data, probes and `summarize.py` are in `docs/benchmark-data/2026-12-20-ryzen3900x-b101/`.
*   **Question:** after D150, 2^22 on 2 and 3 threads stayed at 1.10x to 1.13x of the C++ time (B100). From 2^21 the stores of both phases are streamed (D112), through `stream_row`, a call that is not inlined, with its own head and slices, for each 64-byte piece: the cost per piece D150 removed from the other copies.
*   **Change:** the streamed stores of whole strips go through `copy_rows_to`, a loop of `_mm_stream_pd` of fixed width (4, 8 or 16 values) with no call per piece, under the same conditions as D150's tight copies and where the destination is 16-byte aligned.
*   **Result:** four rounds alternating `main` and the change, `thread_probe.rs` with `with_threads(t)`, otfft-rs time in us (median), forward, `Scale::None`, unpinned:

    | N | threads | main, us | change, us | C++, us | change / main | main / C++ | change / C++ |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | 2^21 | 1 | 19278 | 18817 | 20784 | 0.98 | 0.93 | 0.91 |
    | 2^21 | 2 | 12933 | 11477 | 12480 | 0.89 | 1.04 | 0.92 |
    | 2^21 | 3 | 8825 | 8280 | 8753 | 0.94 | 1.01 | 0.95 |
    | 2^21 | 4 | 7392 | 7108 | 7902 | 0.96 | 0.94 | 0.90 |
    | 2^21 | 6 | 6168 | 6061 | 6095 | 0.98 | 1.01 | 0.99 |
    | 2^21 | 8 | 5673 | 5638 | 6355 | 0.99 | 0.89 | 0.89 |
    | 2^21 | 12 | 5360 | 5305 | 5950 | 0.99 | 0.90 | 0.89 |
    | 2^21 | 16 | 6001 | 5753 | 5572 | 0.96 | 1.08 | 1.03 |
    | 2^21 | 24 | 5618 | 5396 | 5341 | 0.96 | 1.05 | 1.01 |
    | 2^22 | 1 | 41187 | 40672 | 42371 | 0.99 | 0.97 | 0.96 |
    | 2^22 | 2 | 28920 | 26677 | 27027 | 0.92 | 1.07 | 0.99 |
    | 2^22 | 3 | 20188 | 18618 | 18524 | 0.92 | 1.09 | 1.01 |
    | 2^22 | 4 | 15988 | 15248 | 16083 | 0.95 | 0.99 | 0.95 |
    | 2^22 | 6 | 12861 | 12542 | 12808 | 0.98 | 1.00 | 0.98 |
    | 2^22 | 8 | 11616 | 11381 | 13061 | 0.98 | 0.89 | 0.87 |
    | 2^22 | 12 | 10719 | 10650 | 12019 | 0.99 | 0.89 | 0.89 |
    | 2^22 | 16 | 12628 | 11849 | 11395 | 0.94 | 1.11 | 1.04 |
    | 2^22 | 24 | 10885 | 10682 | 11235 | 0.98 | 0.97 | 0.95 |

    2^22 on 2 and 3 threads 0.92x of `main`'s time, against the C++ library 0.99x and 1.01x (1.07x and 1.09x before); every cell at 2^21 and 2^22 0.87x to 1.04x of the C++ time. A first check of three rounds with `thread_one.rs` (`quick.csv`) gave 0.92x to 0.99x on 1 to 24 threads, 1.01x at 2^22 on 12 threads.
*   **What is left at 2^22** (2 threads, `perf record`, cycles a call): the copies and twiddles of our pass about 159 M against about 161 M for the C++ pass; the tile transforms about 75 M against 63 M, the gap of the stages themselves (B96). `Dif8` and `Dif16` tiles took 1.07x to 1.30x of `Dif4`'s time at 2^22 on 2 to 4 threads (three rounds of `thread_one.rs` with `TILE`), so the class stays.
*   **Not claimed:** the real FFT (its half plan from 2^22 runs this path; not measured); the inverse; other machines.


B102: `Isa::Avx512`: the AVX2 stages compiled with AVX-512, then 512-bit middle stages of `Dif8` (D153, D154)
------------------------------------------------------------------------------------------------------------
*   **Machine and compiler:** AMD Ryzen 9 9950X (Zen 5, 16 cores, AVX-512 F, DQ, BW, VL and more), Ubuntu 26.04.1 LTS, Linux 7.0.0-48, rustc 1.100.0; `main` at 4cb1cf4 with the change. The C++ OTFFT was not built on this machine, so it is not in this entry. Data, probes and summaries are in `docs/benchmark-data/2026-12-21-ryzen9950x-b102/`.
*   **Commands:** `isa_probe.rs` and `plan_probe.rs` there, built as examples of `otfft-rs` for the run and not kept in `examples/`, on CPU 2 (`taskset -c 2`), forward, `Scale::Unitary` (the probes' loop; the values stay bounded), a `scratch_len()` work space. `isa_probe 5 0.08` times each class with `Avx2` and with `Avx512` in one process, `with_threads(0)`, the order of the two alternating by round, five rounds: `evex.csv` with the stages of D153 only, `radix8_mid.csv` with the 512-bit `radix8_mid` of D154 too; `python3 -I summarize_isa.py FILE`. `plan_probe 5 0.1` times `ComplexFft::new(n)` (the default, `Avx2`) against `ComplexFft::with_isa(n, Avx512).with_threads(1)` and `RealFft::new(n)` (`process_fwd`, `Scale::None`) against `RealFft::with_kernel_isa(n, default_for_isa(n / 2, Avx512), Avx512).with_threads(1)`, with the default class of D154, five rounds (`plans.csv`, `python3 -I summarize_plans.py plans.csv`). Medians.
*   **Each class, `Avx512` time over `Avx2` time:** the columns of the classes with the stages of D153 alone (`evex.csv`); `Dif8` with the 512-bit middle stages of D154 (`radix8_mid.csv`); and the fastest class on each set in that run, with the ratio of the two.

    | N | Dif4 | Dif8 | Dif16 | Dit4 | Dit8 | Dit16 | `Dif8`, 512-bit | fastest `Avx2`, ns | fastest `Avx512`, ns | ratio |
    |--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
    | 2^6 | 1.02 | 1.00 | 0.96 | 1.01 | 0.92 | 0.92 | 1.00 | 40 (`Dif8`) | 40 (`Dif8`) | 1.00 |
    | 2^7 | 1.04 | 0.97 | 0.96 | 1.02 | 0.93 | 0.91 | 0.85 | 96 (`Dif4`) | 84 (`Dif8`) | 0.88 |
    | 2^8 | 1.00 | 0.98 | 0.97 | 1.01 | 0.97 | 0.86 | 0.84 | 188 (`Dif4`) | 162 (`Dif8`) | 0.87 |
    | 2^9 | 1.01 | 0.97 | 0.96 | 0.99 | 0.95 | 0.84 | 0.83 | 409 (`Dif8`) | 342 (`Dif8`) | 0.83 |
    | 2^10 | 1.01 | 0.96 | 0.96 | 1.00 | 0.97 | 0.90 | 0.77 | 878 (`Dif4`) | 797 (`Dif8`) | 0.91 |
    | 2^11 | 1.01 | 0.94 | 0.96 | 0.99 | 0.97 | 0.91 | 0.78 | 2181 (`Dif4`) | 1791 (`Dif8`) | 0.82 |
    | 2^12 | 1.00 | 0.94 | 0.96 | 1.00 | 0.95 | 0.88 | 0.82 | 4645 (`Dif4`) | 3944 (`Dif8`) | 0.85 |
    | 2^13 | 0.99 | 0.93 | 0.96 | 1.00 | 0.97 | 0.91 | 0.77 | 10589 (`Dif4`) | 8739 (`Dif8`) | 0.83 |
    | 2^14 | 1.00 | 0.94 | 0.95 | 1.00 | 0.97 | 0.91 | 0.79 | 21676 (`Dif4`) | 18315 (`Dif8`) | 0.84 |
    | 2^15 | 1.00 | 0.94 | 0.96 | 1.00 | 0.96 | 0.91 | 0.84 | 53379 (`Dif8`) | 44829 (`Dif8`) | 0.84 |
    | 2^16 | 0.99 | 0.94 | 0.98 | 1.01 | 0.96 | 0.89 | 0.82 | 131534 (`Dif8`) | 108150 (`Dif8`) | 0.82 |
    | 2^17 | 0.99 | 0.95 | 0.95 | 1.00 | 0.97 | 0.90 | 0.88 | 273741 (`Dif8`) | 240440 (`Dif8`) | 0.88 |
    | 2^18 | 0.99 | 0.95 | 0.96 | 1.00 | 0.97 | 0.90 | 0.88 | 555789 (`Dif8`) | 489472 (`Dif8`) | 0.88 |
    | 2^19 | 0.99 | 0.94 | 0.91 | 1.00 | 0.97 | 0.91 | 0.92 | 1335147 (`Dif8`) | 1226473 (`Dif8`) | 0.92 |
    | 2^20 | 0.99 | 0.94 | 0.87 | 0.98 | 1.01 | 0.89 | 0.96 | 5546898 (`Dif8`) | 5300558 (`Dif8`) | 0.96 |
    | 2^21 | 1.00 | 0.99 | 0.86 | 0.98 | 1.02 | 0.94 | 0.98 | 16860579 (`Dif8`) | 16460570 (`Dif8`) | 0.98 |
    | 2^22 | 1.02 | 0.99 | 0.85 | 1.00 | 1.02 | 0.95 | 0.97 | 41568379 (`Dif8`) | 40436629 (`Dif8`) | 0.97 |

    With D153 alone the classes with radix-8 and radix-16 butterflies gain (0.84x to 0.99x, `Dit8` 0.92x to 1.02x), `Dif4` and `Dit4` do not (0.98x to 1.04x). The 512-bit middle stages take `Dif8` to 0.77x to 0.88x from 2^7 to 2^18 and 0.92x to 0.98x from 2^19, where the transform waits for memory. On `Avx512`, `Dif8` is the fastest class at every length; the next took at least 1.07x of its time (`Dit8` at 2^22; `radix8_mid.csv`).
*   **The plans a caller gets:** `ComplexFft::new` against the plan with `Avx512` and its default class `Dif8`, and the same for the real FFT.

    | N | complex new, ns | complex avx512, ns | avx512 / new | real new, ns | real avx512, ns | avx512 / new |
    |--|--:|--:|--:|--:|--:|--:|
    | 2^6 | 36 | 40 | 1.13 | 51 | 51 | 1.00 |
    | 2^7 | 88 | 86 | 0.98 | 57 | 62 | 1.09 |
    | 2^8 | 188 | 160 | 0.85 | 120 | 125 | 1.04 |
    | 2^9 | 404 | 339 | 0.84 | 250 | 233 | 0.93 |
    | 2^10 | 896 | 793 | 0.88 | 547 | 473 | 0.86 |
    | 2^11 | 2415 | 1668 | 0.69 | 1172 | 1063 | 0.91 |
    | 2^12 | 4906 | 3824 | 0.78 | 2732 | 2353 | 0.86 |
    | 2^13 | 10902 | 8628 | 0.79 | 5723 | 4976 | 0.87 |
    | 2^14 | 21330 | 18132 | 0.85 | 12515 | 11572 | 0.92 |
    | 2^15 | 53670 | 45021 | 0.84 | 28109 | 24209 | 0.86 |
    | 2^16 | 153128 | 129539 | 0.85 | 78116 | 56981 | 0.73 |
    | 2^17 | 342326 | 294873 | 0.86 | 183076 | 147806 | 0.81 |
    | 2^18 | 577493 | 506112 | 0.88 | 336793 | 345002 | 1.02 |
    | 2^19 | 2578672 | 2404532 | 0.93 | 672610 | 630682 | 0.94 |
    | 2^20 | 6908472 | 6729824 | 0.97 | 3304684 | 3153212 | 0.95 |
    | 2^21 | 11774330 | 11337061 | 0.96 | 8466283 | 8732645 | 1.03 |
    | 2^22 | 25628644 | 23703310 | 0.92 | 14538149 | 13619566 | 0.94 |

    Complex 0.69x to 0.88x from 2^8 to 2^18 and 0.92x to 0.97x from 2^19. At 2^6 and 2^7 the comparison is not of the same plan: `new` runs 64 and 128 values in one function (D138), which `with_isa` does not set up, so those two rows say nothing about the stages. The real FFT 0.73x to 0.95x at most lengths and 1.02x to 1.09x at 2^7, 2^8, 2^18 and 2^21.
*   **Not claimed:** the C++ library on this machine (neither its AVX2 nor its AVX-512 backend); the inverse; more than one thread; other CPUs, in particular those that lower their clock for 512-bit work; why the real FFT loses at 2^18 and 2^21.


B103: `ComplexFft::new` and `RealFft::new` with `detect()` choosing `Avx512` (D155)
-----------------------------------------------------------------------------------
*   **Machine and compiler:** as B102 (Ryzen 9 9950X, Ubuntu 26.04.1 LTS, rustc 1.100.0). `main` at 4cb1cf4 (`detect()` gives `Avx2`) against the change (`detect()` gives `Avx512`, D153 to D155). Data, probe and `summarize.py` are in `docs/benchmark-data/2026-12-21-ryzen9950x-b103/`.
*   **Command:** `new_probe.rs` there, built as an example of each tree (`main` from `git archive 4cb1cf4`) and not kept in `examples/`; `new_probe LABEL 0.1` times `ComplexFft::new(n)` (forward, `Scale::Unitary`, `scratch_len()` work space) and `RealFft::new(n)` (`process_fwd`, `Scale::None`), one thread from 2^4 to 2^22 and `with_threads(t)` for 4 and 16 threads from 2^16, unpinned; the two builds alternate, the first by round, five rounds; `python3 -I summarize.py new.csv` (medians). `new-dif8-at-128.csv` is the same run with `Dif8` as `Avx512`'s class at 2^7; `n128.csv` compares the two classes there, seven rounds alternating (`Dif16` 0.94x of `Dif8`'s time complex, 0.98x real; 2^6 and 2^8 1.00x to 1.01x).
*   **Result (`new.csv`):**

    | N | threads | complex main, ns | complex change, ns | change / main | real main, ns | real change, ns | change / main |
    |--|--:|--:|--:|--:|--:|--:|--:|
    | 2^4 | 1 | 12 | 10 | 0.88 | 15 | 15 | 0.99 |
    | 2^5 | 1 | 20 | 16 | 0.82 | 19 | 20 | 1.03 |
    | 2^6 | 1 | 36 | 36 | 1.01 | 43 | 37 | 0.87 |
    | 2^7 | 1 | 83 | 82 | 0.99 | 57 | 55 | 0.97 |
    | 2^8 | 1 | 198 | 159 | 0.80 | 122 | 120 | 0.99 |
    | 2^9 | 1 | 406 | 342 | 0.84 | 246 | 231 | 0.94 |
    | 2^10 | 1 | 895 | 784 | 0.88 | 526 | 464 | 0.88 |
    | 2^11 | 1 | 2351 | 1673 | 0.71 | 1164 | 1048 | 0.90 |
    | 2^12 | 1 | 4765 | 3658 | 0.77 | 2810 | 2286 | 0.81 |
    | 2^13 | 1 | 10782 | 8174 | 0.76 | 5949 | 5224 | 0.88 |
    | 2^14 | 1 | 21891 | 18184 | 0.83 | 12849 | 11450 | 0.89 |
    | 2^15 | 1 | 53480 | 44766 | 0.84 | 27475 | 23917 | 0.87 |
    | 2^16 | 1 | 152188 | 128568 | 0.84 | 75524 | 53371 | 0.71 |
    | 2^17 | 1 | 284014 | 260061 | 0.92 | 171249 | 135788 | 0.79 |
    | 2^18 | 1 | 638500 | 492706 | 0.77 | 329011 | 291870 | 0.89 |
    | 2^19 | 1 | 2630924 | 2518014 | 0.96 | 651516 | 634000 | 0.97 |
    | 2^20 | 1 | 7083317 | 6844530 | 0.97 | 3180676 | 3062479 | 0.96 |
    | 2^21 | 1 | 11824123 | 11269447 | 0.95 | 8293606 | 8301118 | 1.00 |
    | 2^22 | 1 | 25819153 | 22167225 | 0.86 | 14037851 | 13929330 | 0.99 |
    | 2^16 | 4 | 120495 | 117485 | 0.98 | 72967 | 54147 | 0.74 |
    | 2^17 | 4 | 308862 | 232757 | 0.75 | 169393 | 133171 | 0.79 |
    | 2^18 | 4 | 470342 | 428719 | 0.91 | 328364 | 292267 | 0.89 |
    | 2^19 | 4 | 1031257 | 994972 | 0.96 | 574801 | 547915 | 0.95 |
    | 2^20 | 4 | 1353300 | 1314563 | 0.97 | 1142411 | 1106893 | 0.97 |
    | 2^21 | 4 | 6085250 | 5901620 | 0.97 | 2119928 | 1995119 | 0.94 |
    | 2^22 | 4 | 12172491 | 11754475 | 0.97 | 7263087 | 7143758 | 0.98 |
    | 2^16 | 16 | 48779 | 47528 | 0.97 | 75684 | 59908 | 0.79 |
    | 2^17 | 16 | 137712 | 134992 | 0.98 | 176015 | 134988 | 0.77 |
    | 2^18 | 16 | 180349 | 167329 | 0.93 | 178008 | 174552 | 0.98 |
    | 2^19 | 16 | 545460 | 527031 | 0.97 | 341287 | 331073 | 0.97 |
    | 2^20 | 16 | 662987 | 647366 | 0.98 | 689367 | 675911 | 0.98 |
    | 2^21 | 16 | 4524044 | 4503024 | 1.00 | 1384420 | 1366878 | 0.99 |
    | 2^22 | 16 | 9386356 | 9191616 | 0.98 | 5577352 | 5663169 | 1.02 |

    One thread: complex 0.71x to 0.88x from 2^8 to 2^18, 0.86x to 0.97x from 2^19, 0.82x and 0.88x at 2^4 and 2^5, 0.99x to 1.01x at 2^6 and 2^7; real 0.71x to 0.99x, 1.00x at 2^21 and 1.03x at 2^5. On 4 and 16 threads 0.74x to 1.00x, real 2^22 on 16 threads 1.02x. In `new-dif8-at-128.csv` real 2^5 was 0.98x and real 2^22 on 16 threads 0.98x.
*   **Not claimed:** the C++ library on this machine; the inverse; the DCT and lengths that are not powers of two; other CPUs.


B104: the system score of the benchmark app on one machine, four runs
--------------------------------------------------------------------
*   **Machine:** Intel Core Ultra 7 268V (8 cores, no SMT, AVX2, no AVX-512), Windows 11 Enterprise, AC power, plan *Ultimate Performance*, with VS Code, Firefox and OneDrive running (the background load was not controlled).
*   **Compiler:** rustc 1.100.0 (0ef1bc386 2026-11-09), release profile, otfft-rs at the state of `main` after PR #159.
*   **Command:** `otfft-bench run --preset standard` four times in a row, one thread pinned and raised (D76); the score of D156 printed on stderr.
*   **Result (MFLOPS, complex / real in brackets):** 17 146 (19 014 / 15 461), 14 941 (16 172 / 13 803), 15 041 (16 709 / 13 539), 16 976 (19 016 / 15 155); 2 to 6 noisy rows of 38 in each. Highest over lowest: 1.15.
*   **Not claimed:** the score on other machines or after a change of the library; the cause of the spread (the background load and the clock were not controlled); that a score of one machine is better or worse than another's.

