Not ported yet
==============

Areas of the C++ library (spec in the DEWETRON repository, `docs/spec/`) and what is planned for
them here. Order as in the README plan.

Rules
-----

*   **PLN-1** `[planned]` A table of the fastest
    class per length and CPU (C++: DIF4 to DIT16, `tools/ffttune`, D12, D14). `Dif4`, `Dif8`,
    `Dif16`, `Dit4`, `Dit8` and `Dit16` are done (CFFT-12, D12 to D16). README step 3.
*   **PLN-2** `[planned]` SIMD with run-time selection: AVX2 and SSE2 with `std::arch` and
    `is_x86_feature_detected!`, a scalar fallback, NEON later (C++ D3). README step 4. Done so
    far: the AVX2 stages of `Dif4`, `Dif8` and `Dif16` (CFFT-13, D17, D18, D19); the `Dit`
    classes and SSE2 are open.
*   **PLN-3** `[planned]` Real FFT and DCT-II (C++: `RealFFT` with N output values, input of `inv`
    destroyed; `RealDCT`). README step 5. Done: `RealFft` for power-of-two lengths (`real.md`,
    D41) and for every even length (RFFT-13, D53); the benchmark against `realfft` is `benches/real_fft.rs` (B27, B28); the DCT-II is `RealDct` (`dct.md`,
    D43).
*   **PLN-4** `[planned]` Any length: mixed radix with 3, 5 and 7, and Bluestein for the other prime
    factors (C++ CFFT-5, CFFT-7, D13). Index products use `u64`, so the overflow of C++ issue #16
    cannot happen. README step 6. Done: the mixed radix for the prime factors 2, 3, 5 and 7, generic
    scalar stages (CFFT-14, D44) with a butterfly per radix (D52); Bluestein for the others (CFFT-15, D45). AVX2 stages since D54 and D55 (the first stage too). Open: NEON measurement (SSE2 and NEON stages since D65), the break-even between Bluestein and the
    generic stages.
*   **PLN-5** `[planned]` Threads with thresholds at the measured break-even (C++ CFFT-11, D17). README
    step 7. Done: `ComplexFft::with_threads` for power-of-two lengths with `std::thread`, a fused
    two-phase transform from 2^19 (CFFT-16, D48, B32; D46 and B29 are the first version). `ComplexFft::new` uses the one-thread two-phase transform from 2^20 to 2^22 (CFFT-18, D50).
    Open: the real FFT, the DCT, mixed radix and Bluestein on threads, a
    thread pool (the cost of a call is mostly thread starts), thresholds per class and thread count.
*   **PLN-6** `[planned]` Benchmarks against `realfft` (with the real FFT) and a table that compares
    with the C++ numbers in `docs/benchmarks.md` of the fork, run on the same machine. The complex
    comparison with RustFFT is done (BLD-7), and the one with FFTW, with the method of the C++
    benchmark (BLD-8, B5).
*   **PLN-7** `[done]` A port of the `ffttune` tool: it times each kernel per power-of-two
    length, checks the results, prints a table of the fastest class per length, and writes a
    tuning file that the library can load (C++ D12, D22, D23; FAC-9 to FAC-13). Kept as a tool
    outside the library; the built-in table changes only after a measurement and a reviewed
    commit, as in the C++ library. README step 8. Done: `docs/spec/tuning.md` (TUN-1 to TUN-6, D47).
    Open: a threaded table, other lengths, a check of the file against the machine.
*   **PLN-8** `[done]` AVX-512 kernels with run-time selection: `Isa::Avx512` (D153, CFFT-13), the AVX2 stages compiled with
    AVX-512 F, DQ and VL and the bits of the scalar stages; 512-bit middle stages of `Dif8`, its default class from 2^6 but
    2^7 (D154, D155); `detect()` chooses it where the CPU has it (D155), and a tuning table's `avx2` entries apply to it where it
    has no `avx512` one. README step 4.8. Started on request before the goal against C++ AVX2 was met on an AVX-512 machine,
    which D127 had waited for. On a Ryzen 9 9950X `new` takes 0.71x to 0.97x of the time it took with AVX2 at most lengths on one
    thread (B103). Open: 512-bit forms of `Dif16`, `Dit8`, `Dit16` and of the first and last stages; the comparison with the C++
    AVX-512 backend on the same machine; a CPU that lowers its clock for 512-bit work.

Questions
---------

*   Does the port aim to match the C++ results bit for bit (same operation order) or only within
    rounding? Today only within rounding is tested.
