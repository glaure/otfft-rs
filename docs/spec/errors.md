Errors
======

What the crate refuses, and what the caller then sees.

Rules
-----

*   **ERR-1** `[done]` `ComplexFft::new(n)` returns `Error::UnsupportedLength(n)` for `n = 0` only
    (every other length has a plan: CFFT-14, CFFT-15). `with_kernel` also refuses a length that is not a power of two; `RealFft::new` refuses 0, 1 and odd lengths,
    `RealDct::new` 0 and odd lengths above 1 (D53). (`refuses_lengths_and_buffers_it_cannot_handle`,
    `zero_is_refused_and_wrong_buffers_change_nothing` in `tests/bluestein.rs`)
*   **ERR-2** `[done]` `process` returns `Error::WrongBufferLength { expected, got }` if `x` or the
    scratch buffer does not have exactly `len()` elements (`scratch_len()` for the scratch buffer: `len()`, `len() + 64` from 2048 (where `len()` is accepted too, CFFT-8, D124), or `2 L` for a Bluestein plan, CFFT-15); `expected` names `scratch_len()`. (`refuses_lengths_and_buffers_it_cannot_handle`, `a_padded_scratch_gives_the_same_bits_wherever_it_lies`)
*   **ERR-6** `[done]` `ComplexFft::with_kernel_isa` returns `Error::IsaUnavailable(isa)` for an
    instruction set that the CPU (or the build target) does not have; it is never selected by
    `new`. (`an_unavailable_isa_is_refused_and_detect_is_available`)
*   **ERR-3** `[done]` A refused call leaves `x` unchanged. (`a_refused_call_leaves_the_data_unchanged`)
*   **ERR-4** `[built]` `Error` implements `Display` and `std::error::Error`.
*   **ERR-5** `[built]` The `*_alloc` methods allocate their own scratch buffer and so cannot hit a
    buffer length error; they panic (`expect`) only if `x` has the wrong length. That is a caller bug,
    not a runtime condition.

In the C++ library
------------------

*   A length that is not supported is not an error there: odd lengths for the real FFT and DCT are
    undocumented (C++ spec, RFFT questions). Here every unsupported case returns an error.

Decided
-------

*   D4.

Questions
---------

*   Should the `*_alloc` methods return `Result` instead of panicking on a wrong `x` length?
