Real FFT
========

`RealFft`: out-of-place transform from `f64` samples to a `Complex` spectrum, and back. Even lengths
from 2 (RFFT-3, RFFT-13; D53), the half-length complex transform being any plan of `ComplexFft::new`. Behaviour of the C++ `RealFFT` (its `docs/spec/real.md`,
RFFT-1 to RFFT-5, RFFT-9, RFFT-12) where it is documented there.

Rules
-----

*   **RFFT-1** `[done]` `process_fwd(x, y, scale)` reads `n` real values `x` and writes the whole
    spectrum to `y`, `n` bins: bin `k` is `sum over j of x[j] * exp(-2 pi i j k / N)` times the scale,
    for every `k` in `0..n`, so the upper half is the conjugate mirror of the lower one (bin `0` and
    bin `n/2` are real, and `y[n-k]` is the exact conjugate of `y[k]`). `x` is not changed. It matches
    the direct sum with an error below `1e-9 * N`, lengths 2 to 2^11.
    (`forward_matches_the_direct_sum_in_every_bin`, `the_spectrum_is_conjugate_symmetric`)
*   **RFFT-2** `[done]` `process_inv(x, y, scale)` reads the whole spectrum `x` (`n` bins) and writes
    `n` real values `y`: `y[j] = sum over k of x[k] * exp(+2 pi i j k / N)` times the scale. **The
    input `x` is destroyed.** (`inverse_matches_the_direct_sum`)
*   **RFFT-3** `[done]` The length is even and at least 2. `RealFft::new` returns
    `Error::UnsupportedLength(n)` for 0, 1 and odd lengths (a power of two was required before D53).
    (`n_equal_two_works_and_odd_lengths_are_refused`)
*   **RFFT-4** `[done]` Forward followed by inverse gives back the input when the scales fit: `fwd`
    then `inv`, `fwd0` then `invn`, `fwdu` then `invu`, lengths 2 to 2^16, error below `1e-12 * N`.
    (`forward_then_inverse_returns_the_signal`)
*   **RFFT-5** `[done]` The scales are those of CFFT-5 (and of the C++ library), `N` the number of
    real values: `fwd` 1/N, `fwd0` none, `fwdu` 1/sqrt(N), `inv` none, `invu` 1/sqrt(N), `invn` 1/N.
    The functions `fwd`, `fwd0`, `fwdu`, `inv`, `invu` and `invn` panic on a buffer of the wrong
    length (as the `*_alloc` methods of `ComplexFft`, ERR-5); `process_fwd` and `process_inv` return
    an error. (`forward_matches_the_direct_sum_in_every_bin`, `inverse_matches_the_direct_sum`)
*   **RFFT-6** `[done]` N = 2 works: `fwd0` of `[a, b]` is `[a + b, a - b]`, and `invn` gives it back.
    (`n_equal_two_works_and_other_lengths_are_refused`)
*   **RFFT-7** `[done]` A buffer of the wrong length is refused with `Error::WrongBufferLength`, and the
    call changes nothing (ERR-2, ERR-3). (`a_wrong_buffer_is_refused_and_nothing_changes`)
*   **RFFT-8** `[gap]` Speed: right is at least as fast as `realfft` at the same length. Today the
    forward transform takes 1.05x to 3.01x and the inverse 0.90x to 2.12x the time of `realfft`
    (`docs/benchmarks.md`, B28; the split is AVX2, D42; one CPU, and `realfft` writes N/2 + 1 bins where
    this writes N). The inverse is faster at N = 8192; the forward transform at no length measured. The
    shortest lengths (B33, N = 4 to 128, forward): 3.1x, 2.0x, 2.2x, 2.1x, 2.2x, 1.6x the time of
    `realfft`; the inner transform of N <= 32 is straight-line (CFFT-17) and the split of N <= 32 is one loop over
    the bins (D49; one complex value per SSE2 register on x86-64, D142).
*   **RFFT-13** `[done]` `RealFft::new(n)` also makes a plan for every even `n` of at least 2 (the complex transform of
    length `n / 2` is planned as `ComplexFft::new(n / 2)`, with the class of `Kernel::default_for_isa` (D145): mixed radix or Bluestein, CFFT-14, CFFT-15; D53). The forward and the
    inverse transform give the direct sum in every bin (error below `1e-9 * N`) for every even `n` up to 260, with all
    three scales, and the round trip for `2 * 10007`, `2 * 3^9`, `2 * 7^5` and `2 * 3 * 11 * 13 * 17`. Odd lengths, 0 and 1 are refused with
    `Error::UnsupportedLength` (RFFT-3, RFFT-12); `with_kernel_isa` still needs a power of two. When the half plan is
    Bluestein the call allocates a scratch buffer of that plan's `scratch_len()`. Speed: 1.5x to 5.0x the time of `realfft`
    (B37). (`every_even_length_matches_the_direct_sum`, `the_inverse_round_trips_and_matches_the_direct_sum`,
    `long_lengths_with_bluestein_and_mixed_halves`, `odd_lengths_and_zero_and_one_are_still_refused` in `tests/real_other.rs`)
*   **RFFT-14** `[done]` `RealFft::with_threads(t)` runs the complex transform of length `n / 2` as
    `ComplexFft::with_threads(t)` does (CFFT-16), from `RealFft::THREADS_MIN_LEN` (2^18, D118) with
    `RealFft::min_threads(n)` threads or more, that is `ComplexFft::min_threads(n / 2)` except at 2^18 (6, where the half plan's 5
    made the inverse 1.11x slower, D149, B98): 6 at 2^18, 3 at 2^19, 2 from 2^20; 2^17 stays on one thread although its half plan alone would take threads (`with_threads_follows_the_half_plan`
    in `tests/real_threads.rs`); `threads()` tells the count, `is_two_phase()` whether the half plan is two-phase, and
    `with_threads(0)` gives the plain plan back. `with_threads_from(t, min_len)` makes the two-phase half
    plan whatever the length. The split steps run on the same number of threads as the half plan, in
    pieces of bins (D106): forward, bin 0 on the calling thread and the bins 1 to N/4 in even-sized pieces
    starting at odd bins; inverse, the pre-pass and the copy to the real output in pieces of both halves. Forward and inverse give the direct sum in every bin (error below `1e-9 * N`)
    for 2^3 to 2^11 on 1 to 64 threads with all three scales, every class and instruction set gives the
    plain plan's result (below 1e-12), and 2^20 on 4 threads matches the direct sum at sampled bins and
    round-trips. The pieces run on the kept threads of the half plan (D109), a thread taking every `w`-th piece of its `w`. Speed: B55, B58, B61; D98, D106, D109. (`forward_on_threads_matches_the_direct_sum`,
    `inverse_on_threads_matches_the_direct_sum`, `every_class_on_threads_gives_the_plain_result`,
    `with_threads_follows_the_half_plan`, `a_long_plan_on_threads_round_trips_and_matches_sampled_bins` in
    `tests/real_threads.rs`)
*   **RFFT-9** `[done]` Every instruction set of this CPU gives the result of the direct sum in both
    directions (RFFT-1, RFFT-2); `Isa::Sse2`, `Isa::Avx2` and `Isa::Avx512` (D153) give the bits of the scalar one for the
    three scales, lengths 2 to 2^11, and `Isa::Avx2Fma` differs by rounding only (below 1e-13 of the
    largest value). (`every_isa_gives_the_scalar_bits_and_the_direct_sum`)

How it works
------------

A complex transform of length `n/2` on the pairs `x[2j] + i x[2j+1]`, then a split step that
separates the spectra of the even and the odd samples and combines them with the factors
`exp(-2 pi i k / N)` (D41); with AVX2 two bins at a time (D42). The forward split computes one
product per pair of bins `k`, `m - k` (`m = n/2`) with the factors `u[k] = (1 + i w^k) / 2` kept in the plan:
`c = u[k] (a - b)` with `a = Z[k]`, `b = conj(Z[m - k])`, then `X[k] = a - c` and `X[m - k] = conj(b + c)`,
as the C++ OTFFT does; it multiplies by the scale only when there is one (D122; with AVX2 the scale is a constant of
the loop, D139). Up to `n = 32` on x86-64 the split runs one complex value per SSE2 register, unless the plan is
`Isa::Scalar`, with the same bits (D142: `every_isa_gives_the_scalar_bits_and_the_direct_sum` in `tests/real.rs`). The
inverse on one thread runs its split and its final copy whole, on more threads in one piece per thread (D106, D142). The upper half of `y` is the scratch buffer of the complex transform, so
no buffer is allocated. The complex transform reads the pairs of `x` in its first stage, also where it is a
one-function transform of 64 or 128 (D56, D139: `new_reads_its_input_directly_and_keeps_the_bits_of_its_class` in
`tests/real.rs`).

Decided
-------

*   D41, D42, D98, D122, D139, D142, D145, D153.

Questions
---------

*   Should `process_fwd` also offer the half spectrum (`n/2 + 1` bins), as `realfft` does? The C++
    library writes all `N` bins (RFFT-1 of the C++ spec), which is kept here.
