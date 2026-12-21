<img src="docs/logo.svg" width="96" alt="">

# otfft-rs

A Rust port of [OTFFT](http://wwwa.pikara.ne.jp/okojisan/otfft-en/download.html) by OK Ojisan
(Takuya OKAHISA), based on the Stockham autosort FFT. MIT
license, with the notices of the original author and of the DEWETRON fork (see `LICENSE`).

The C++ fork and its measurements are the reference: <https://github.com/DEWETRON/otfft>
(`docs/benchmarks.md` has the speeds to compare with, `docs/spec/` the behaviour rules).

## Goal

otfft-rs is meant to show, by measurement, that Rust code can be as fast as C++ code: the same
algorithm, written in safe Rust where possible and without dependencies, matching the C++ OTFFT it is
ported from (D116).

*   **What counts:** the C++ OTFFT of the DEWETRON fork and otfft-rs, built for and run on the same
    machine, timed by the same code (`otfft-bench`, or a benchmark recorded in `docs/benchmarks.md` with
    the machine, the compilers and the command, AGENTS.md rule 9). On x86-64 the measure is the C++ backend of the
    instruction set that otfft-rs's default runs: the AVX2 backend (`--cpp-backend avx2`) on a CPU without AVX-512, the
    AVX-512 backend (`--cpp-backend avx512`, which is also the C++ `AUTO` from v11.6.0-rc4) on a CPU with it (D127, D155).
*   **When it is met:** otfft-rs takes at most the C++ library's time, within the noise of the run, for
    every transform the two share (complex and real, forward and inverse), at every power-of-two length
    from 2^4 to 2^22 and on 1 to all threads, on x86-64 with AVX2 and on AArch64.
*   **Where it stands:** on a Ryzen 9 3900X against the C++ AVX2 backend (B90, 2^4 to 2^22, both
    directions, after D141): on one thread the complex transform at or below the C++ time (within 0.01) at 2^4 to
    2^6, 2^12 and 2^17 to 2^19, and the inverse also at 2^7; 1.13x to 1.30x at 2^8 to 2^11 and 2^13 to 2^16
    (the forward also at 2^7), 1.00x to 1.14x from 2^20; the real forward 1.42x to 1.44x at 2^4 and 2^5, 1.16x to 1.24x from 2^6 to 2^12; on 4 to 24
    threads the complex transform mostly 1.05x to 1.45x, the real one mostly 0.9x to 1.2x (B90). Since D148 to
    D150 the complex forward at 2^16 to 2^22 on 2 to 24 threads takes 0.61x to 1.15x of the C++ time, above 1.1x
    only at 2^16 on 2 and 3 threads (the plain plan), 2^19 on 4, 2^20 on 16 and 2^22 on 2 and 16 threads (B100);
    since D151, 2^21 and 2^22 on 1 to 24 threads take 0.87x to 1.04x (B101).
    AArch64 is not compared yet.

## Status

A scalar Stockham FFT for power-of-two lengths (classes `Dif4`, `Dif8`, `Dif16`, `Dit4`, `Dit8` and `Dit16`, step 3 in progress), with the names
and scales of the C++ library (`fwd` divides by N, `inv` does not). It is not yet as fast as the
C++ library: on a Ryzen 9 3900X it takes 0.8x to 2.2x its time, about 2x at the shortest lengths
and from N = 2^20 (`docs/benchmarks.md`, B15).

```rust
use otfft_rs::{Complex, ComplexFft};

let fft = ComplexFft::new(1024).unwrap();
let mut x = vec![Complex::new(1.0, 0.0); 1024];
let mut scratch = vec![Complex::default(); fft.scratch_len()];
fft.process(&mut x, &mut scratch, otfft_rs::Direction::Forward, otfft_rs::Scale::Length).unwrap();
```

`cargo test` runs the checks against the direct DFT sum, round trips, all scales and the refused
inputs.

## Benchmark app

`otfft-bench` times otfft-rs against RustFFT, `realfft`, the C++ OTFFT and FFTW on your machine, checks
every result, and saves a profile that can be sent as a GitHub issue (`docs/spec/benchui.md`).
Its *Spectrum* view shows the spectrum and the spectrogram of a test signal for the settings of an FFT
channel: data size, window, A/C/Z weighting, overlap and amplitude spectrum (UI-29).

![otfft-bench showing a Standard run on a Ryzen 9 3900X: a chart of time per transform against N for
otfft-rs, RustFFT, the C++ OTFFT and FFTW, and the table of times and ratios](docs/bench-app.png)

```bash
cargo run --release -p otfft-bench-app --bin otfft-bench          # the window
cargo run --release -p otfft-bench-app --bin otfft-bench -- help  # the command line
```

The picture is a Standard profile of a Ryzen 9 3900X (Ubuntu 26.04.1, C++ OTFFT v11.6.0-rc3, FFTW 3.3.10),
drawn by the app itself: `OTFFT_BENCH_OPEN=<profile.json> OTFFT_BENCH_SCREENSHOT=docs/bench-app.png otfft-bench`
(UI-26).

## Documentation

- [docs/spec/](docs/spec/README.md): what the crate does, rule by rule, with status tags and the tests
- [docs/decisions.md](docs/decisions.md): why it is built this way
- [docs/benchmarks.md](docs/benchmarks.md): measurements, with machine, compiler and command

## Plan

1. [x] Radix-2 Stockham, tests against the direct sum.
2. [x] Benchmark against RustFFT (criterion, as dev-dependencies only) and, with the optional
   feature `fftw` and the system `libfftw3`, against FFTW with the method of the C++ benchmark
   (`cargo bench --features fftw --bench vs_fftw`, B5, D11); `realfft` joins with step 5.
   Baseline: 4x to 14x slower than RustFFT ([docs/benchmarks.md](docs/benchmarks.md), B1).
3. [ ] Radix-4, 8 and 16 DIF/DIT kernels (the C++ classes DIF4 to DIT16), a table of the fastest
   class per length like `ffttune` produces. The best class differs between CPUs (C++
   benchmarks: Intel, Ryzen 9 9950X, Ryzen 9 3900X), so every class stays, even one that is slower
   on the development machine (D12), and step 8 chooses. Done: `Dif4`, `Dif8`, `Dif16`, `Dit4`, `Dit8` and `Dit16` (D8, D9, D12, D13, D14, D15, D16; on the
   Ryzen 3900X `Dif8` is fastest at 13 of 14 lengths, B6). The classes of step 3 are done; the table of the fastest class per length is step 8.
4. [ ] SIMD: AVX2 and SSE2 with run-time selection (`std::arch`, `is_x86_feature_detected!`),
   scalar fallback; later NEON. Started: the `Isa` choice and the AVX2 stages of `Dif4`, `Dif8` and
   `Dif16` (D17, D18, D19, B10 to B12; from N = 256 to 2^18 they are 1.6x to 2x, `Dif4` and `Dif8`, and 1.5x
   to 1.6x, `Dif16`, as fast as their scalar forms). Since then the first stage (`s = 1`) of `Dif4`
   and `Dif8` is vectorised (D20, B13: `Dif4` 2x to 4x faster up to N = 2^18; `Dif8` up to 1.5x faster
   there and 5% to 8% slower from 2^19), and the last stage applies the scale (D21, B14).
   Next, in this order (after a review of the C++ library on 2026-12-14):
   1. Done: the first stage (`s = 1`) of `Dif8` and `Dif4` in AVX2, two values of `p` at once, as the
      C++ kernels do. The result stays equal to the scalar one bit for bit.
   2. Done: scaling inside the last stage instead of a separate pass (C++ `scalepz2` in its end
      stages).
   3. Done: compared with the C++ library on the same machine (D22, B15). The gap is largest at
      the shortest lengths and from N = 2^20, where the C++ library uses `TwoPhase`.
   4. Done: FMA is its own instruction set, `Isa::Avx2Fma` (D24, B16), so `Isa::Avx2` keeps the
      scalar result bit for bit. On the Ryzen 3900X it is 0% to 9% faster, mostly within noise; `detect()` does
      not choose it.
   5. Done: the `Dit` classes in AVX2 (D25 to D27, B17 to B19). Every class now has AVX2 stages.
   6. SSE2: `Isa::Sse2` with stages for every class, one per commit, is done (D28 to D33, B20 to B25; the time of the
      SSE2 stages is 0.26 to 0.72 of the scalar one for `Dif4`, 0.63 to 0.91 `Dif8`, 0.61 to 0.72 `Dif16`, 0.25 to 0.75
      `Dit4`, 0.48 to 0.95 `Dit8` and 0.49 to 1.22 `Dit16`, on the Ryzen 3900X). `detect()` chooses SSE2 when AVX2 is missing, with `Dif4` up to 2^19 (D40, B26).
   7. NEON: `Isa::Neon` and the stages of every class are written (D34 to D39), checked by CI only (no ARM machine here, no
      measurement). Next: measure on an ARM machine, then `detect()`.
   8. AVX-512 (PLN-8): `Isa::Avx512` runs the AVX2 stages compiled with AVX-512 (D153) and the middle stages of `Dif8` on
      512-bit vectors (D154), with the bits of the scalar stages; its default class is `Dif8` (`Dif16` at 2^7). `detect()` chooses
      it where the CPU has it (D155): on a Ryzen 9 9950X `new` takes 0.71x to 0.97x of its AVX2 time at most lengths on one
      thread, complex and real, and 0.74x to 1.00x on 4 and 16 threads (B103).

   Complex 16 and 32 with AVX2 run in registers (D58, B43): 13.7 ns and 30.6 ns, at the times of the C++ library and RustFFT; 64 and 128 run their two stages in one function (D138, B86): 0.96x to 0.99x and 1.01x to 1.19x of the C++ time.

   Also in the C++ library and not ordered yet: the distance between input and work buffer (D31),
   and for large N the classes `TwoPhase` and `FourStep` (D43, D63).
5. [ ] Real FFT and DCT-II (C++: `RealFFT`, `RealDCT`).
   Done: `RealFft` for power-of-two lengths, `N/2` complex FFT and a split (D41, `docs/spec/real.md`); 1.05x to 3.01x (forward) and
   0.90x to 2.12x (inverse) the time of `realfft` with the AVX2 split (D42, B28; B27 was 1.26x to 2.76x and 1.21x to 2.64x
   with the scalar one). The shortest lengths (N = 4 to 128, forward) took 1.6x to 3.1x the time of `realfft` after D49 (straight-line
   transforms for 2 to 16, B33; B28 had 2.1x to 3.0x at 16 to 64); the gap at 2^20 is the complex transform of length 2^19, which runs out of cache (B31, B40); the first stage reads the real input directly since D56, so the forward transform takes 0.88 to 0.94 of its earlier time (B40). Also done: the DCT-II, `RealDct` (D43, `docs/spec/dct.md`): its own loops are scalar, the real FFT inside
   uses the instruction set that `Isa::detect` chooses; not benchmarked.
   The C++ library has since made it much faster; start from its D44, D45, D50, D66, D67 and D71.
6. [x] Other lengths: mixed radix 3, 5, 7 and Bluestein for large prime factors (C++ roadmap R1.4,
   R1.5; keep the prime-length bug of issue #16 out: use `usize`/`u64` for index products).
   Also from the C++ library: large prime factors go to Bluestein (D13), which pads to a smooth length
   and makes the spectrum of its kernel once (D41, D42); AVX passes for radix 3, 5 and 7 (D28, D64).
   Done: `ComplexFft::new` takes lengths with the prime factors 2, 3, 5 and 7, with generic scalar
   mixed-radix stages (D44, CFFT-14), with a butterfly per radix since D52: 2.1x to 5.3x the time of RustFFT (B36; it was 8x to 16x, B35). Bluestein for the other lengths, padded to a power of
   two (D45, CFFT-15): 1.2x to 1.8x from N = 101, 8x to 15x for N = 11, 13, 22 (B35). The real FFT and the DCT-II work for every even length (D53, RFFT-13, B37). AVX2 stages for mixed radix (D54, B38; the first stage too, D55, B39): 1.07x to 3.0x the time of RustFFT up to 10^5, 1.9x at 10^6 (was 2.1x to 5.3x). Radix 8 and the power of two first (D59, B45): 0.85x to 0.99x of the earlier time, still 1.5x to 1.7x the best of C++, RustFFT and FFTW (B44). Two-phase transform for the mixed radix from 2^19 (D60, B46, after the C++ `TwoPhaseMixed`): 10^6 takes 0.78x of its time, 13.4 ms; with an AVX2 phase 2 (D61, B47) 11.7 ms; the split avoids 4 KiB strides and the range goes to 16,000,000 (D62, B48) (1.17x the best of C++, RustFFT and FFTW, B44). The first mixed stage and a constant direction in the AVX2 stages (D63, B49): 0.77x to 0.94x of the earlier time, now 1.26x to 1.44x the best of C++, RustFFT and FFTW for the smooth lengths up to 10^5 and 1.10x at 10^6. Bluestein pads to a smooth length where that is faster (D64, B50): 0.32x to 0.9x of the time at 3001 to 300007, primes now 1.2x to 1.65x the best of the others. SSE2 and NEON stages for mixed radix from one generic butterfly source (D65, B51): SSE2 takes 0.83x to 0.9x of the scalar time, so a CPU without AVX2 gets it; NEON is written and checked by CI only. Next: threads for the mixed two-phase, NEON on an ARM machine.
7. [x] Threads, thresholds at the measured break-even (C++ D17). Done: `ComplexFft::with_threads`, a
   fused two-phase transform after the C++ `TwoPhase` on `std::thread::scope` (not rayon: the library has
   no dependencies; D46, D48, CFFT-16): from 2^19 with two or more threads, 1.15x to 5.26x the speed of
   the plain plan from 2^19 to 2^22, and from 2^20 to 2^22 with one thread, 1.17x to 1.33x (B32). `ComplexFft::new` picks the one-thread two-phase transform at 2^20 to 2^22 (D50, B34), and from 2^19 (D57, B41: 1.17x). Open:
   2^23 and above on one thread (C++ `FourStep`), the DCT on threads, and a per-machine choice of the
   one-thread two-phase transform: on a Core i7-1165G7 it takes 1.30x to 1.61x of the plain plan's time (D129, B81).
   Also done: the real FFT on threads, `RealFft::with_threads` (D98, RFFT-14): its complex transform of half the
   length on threads, from 2^20; 1.24x to 2.70x the speed of one thread at 2^20 to 2^23 (B55). Its split steps on the same threads (D106): 0.77x to 0.78x of the forward time on 12 threads at 2^20 and 2^21 (B58). Both phases of the threaded transform in one scope with a barrier (D107): 0.87x to 0.88x of the complex time on 12 threads at 2^19 and 2^20 (B59). The threads kept with the plan, each on a core of its own (D108): 0.64x at 2^20 and 0.80x at 2^21 on 12 threads (B60). The real FFT's split steps on those threads (D109): the inverse 0.82x to 0.94x on 12 and 24 threads, the forward 0.88x to 1.00x, and 1.06x on 4 threads at 2^21 and 2^22 (B61). The cores chosen across the groups that share a cache (D110): 4 threads take 0.66x to 0.86x of that time from 2^20, the complex transform at 2^19 1.06x (B62). The tiles of a plan of `new` take the class of their length, `Dif4` with AVX2 instead of `Dif8` (D111): one thread 0.85x to 0.91x of the complex time at 2^20 to 2^22 (B64). Strips placed by the buffers' address, with non-temporal stores from 2^21 (D112): 0.65x to 0.90x of the complex time from 2^21 on 1 to 12 threads, and buffers on a 64-byte line no longer slow on one thread (0.73x at 2^19, 0.76x at 2^20) (B65). Phase 2's twiddle factors two at a time with AVX2 (D113): one thread 0.85x to 0.93x of the complex time at 2^19 to 2^22 (B66). 2^19 on threads in strips of 16 (D115): 0.71x to 0.94x on 2 to 24 threads (B69). Threads below 2^19 where they pay (D117): 2^16 and 2^17 from 6 threads, 2^18 from 3: 0.42x to 0.90x of the one-thread time (B71).
   The C++ library now uses two-phase algorithms for this (`TwoPhase`, `TwoPhaseMixed`: D35, D40).
8. [x] Port of the `ffttune` tool (C++ `tools/ffttune`, R1.8, D12, D22, D23): a tool that times
   every kernel of step 3 per power-of-two length, checks each result against the direct sum or
   a reference kernel, prints a table, and writes a tuning file that the library can load to pick
   the fastest class per length. Needs the kernels of step 3 (the table of the fastest class
   there is first written by hand from the measurements); worth more after the SIMD kernels of
   step 4.
   Done: `src/bin/ffttune.rs` (`cargo run --release --bin ffttune -- --out FILE`), `Tuning` and
   `ComplexFft::with_tuning` (D47, `docs/spec/tuning.md`); measured table in B30. The built-in rule
   `Kernel::default_for_isa` is unchanged. A table written with `ffttune --isa avx2fma` opts in to
   the fused multiply-add, which `Isa::detect()` never chooses (D24, D130). Open: threaded table, other lengths, a check of the file
   against the machine.

## Design notes

- A plan holds only the twiddle factors and is immutable, so it can be shared between threads. The
  scratch buffer comes from the caller (`process`); the `*_alloc` methods allocate one per call.
  The C++ library keeps the buffer in the object and says "one object per thread".
- `Complex` is `#[repr(C)]` with the layout of `OTFFT::complex_t`, so data can be exchanged with
  the C++ library without copying (for comparing results across the two).
- No dependencies in the library.
