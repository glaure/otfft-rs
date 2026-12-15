DCT
===

`RealDct`: in-place DCT-II on `&mut [f64]`, and its inverse. Length 1 and even lengths (D53; the real
FFT of length `N` inside, so odd lengths above 1 are refused). Behaviour of the C++ `RealDCT` (its `docs/spec/dct.md`, DCT-1 to DCT-5, DCT-7) where it
is documented there.

Rules
-----

*   **DCT-1** `[done]` `fwd0` computes the DCT-II `X[k] = sum over n of x[n] * cos(pi (n + 1/2) k / N)`
    (half of what FFTW's `REDFT10` computes; not orthogonalised), with an error below `1e-10 * N`,
    lengths 1 to 2^11. (`forward_matches_the_direct_sum`, `constant_and_alternating_inputs`)
*   **DCT-2** `[done]` The inverse (`inv`, `inv0`) computes
    `x[n] = X[0] + 2 sum over k >= 1 of X[k] cos(pi (n + 1/2) k / N)`, so that it undoes `fwd` (below),
    lengths 1 to 2^10. (`inverse_matches_the_direct_sum`)
*   **DCT-3** `[done]` Scales are those of the C++ library (its DCT-4): `fwd` and `fwdn` divide by N,
    `fwd0`, `inv` and `inv0` do not scale, `invn` divides by N. There is no unitary function
    (`process` takes the scale `Scale::Unitary` as the factor `1/sqrt(N)` only; it does not
    orthogonalise). `inv` after `fwd` and `invn` after `fwd0` give back the input, lengths 1 to 2^16,
    error below `1e-12 * N`. (`forward_then_inverse_returns_the_signal`)
*   **DCT-4** `[done]` The plan is made for 1 and for every even length; `N = 1` is the identity (times the
    scale), `N = 2` works. 0 and odd lengths above 1 are refused with `Error::UnsupportedLength`. For an even length
    that is not a power of two the forward and the inverse transform give the direct sum (error below `1e-9 * N`) for every
    even `N` up to 130 and for 1000, 2520 and 10,006, and the round trip.
    (`small_lengths_work_and_odd_lengths_are_refused`, `the_dct_matches_the_direct_sum_and_round_trips_for_even_lengths`
    in `tests/real_other.rs`)
*   **DCT-5** `[done]` `process(x, y, z, dir, scale)` works with the caller's work buffers `y` (real) and
    `z` (complex), both of `scratch_len()` values, and gives the same result as the `*_alloc`
    functions; a buffer of the wrong length is refused with `Error::WrongBufferLength` and nothing
    changes (ERR-2, ERR-3). The `*_alloc` functions allocate their buffers and panic if `x` has the
    wrong length (ERR-5). (`process_matches_the_alloc_functions_and_refuses_wrong_buffers`)
*   **DCT-6** `[gap]` Speed: not measured. The DCT runs a real FFT of length N (RFFT-8 is a gap) and
    two passes of reordering and weighting; no comparison with another library exists in the
    benchmarks yet. No claim.

How it works
------------

The samples are reordered (`y[p] = x[2p]`, `y[N-1-p] = x[2p+1]`), the real FFT of `y` gives `Y`, and
`X[k] = Re(Y[k]) cos(pi k / 2N) + Im(Y[k]) sin(pi k / 2N)` (D43). The inverse builds the spectrum
`Z[0] = X[0]`, `Z[k] = exp(i pi k / 2N) (X[k] - i X[N-k])`, runs the inverse real FFT, and undoes the
reordering.

Decided
-------

*   D43.

Questions
---------

*   Add `fwdu` and `invu` for an orthonormal DCT (the C++ spec asks the same)?
