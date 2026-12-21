Complex FFT
===========

`ComplexFft`: in-place discrete Fourier transform on `&mut [Complex]` (`Complex`: two `f64`, `re`
and `im`). Any length from 1 up: powers of two, lengths made of the prime factors 2, 3, 5 and 7 (CFFT-14), and
the others through Bluestein (CFFT-15).

Rules
-----

*   **CFFT-1** `[done]` `ComplexFft::new(n)` makes a plan for length `n`, a power of two from 1
    up. (`forward_matches_the_direct_sum`, lengths 1 to 2^11)
*   **CFFT-14** `[done]` `ComplexFft::new(n)` also makes a plan for a length that is not a power of two and
    has only the prime factors 2, 3, 5 and 7 (mixed radix, D44). Both directions and all three scales match
    the direct sum in every bin (error below `1e-9 * N`) for every such length up to 400, and `fwd` then
    `inv`, `fwd0` then `invn` give back the input up to 3^9, 5^6, 7^5 and 13440. Such a plan has no
    algorithm class (`kernel()` is `None`, CFFT-12); `isa()` is `Avx2` on a CPU with AVX2 (stages with two values per register, D54), else `Sse2` (D65, one value per register), else `Scalar`; all give the same bits (CFFT-20);
    `with_kernel` and `with_kernel_isa` still need a power of two. Speed: a `[gap]`: 1.5x to 1.7x the time of the best of the C++ library, RustFFT and FFTW at 480 to 10^6 (B45; it was 1.6x to 1.9x, B44); the stages have a butterfly for each radix (2, 3, 4, 5, 7, 8: the power of two as 8s then a 4 or 2, first, then the odd primes, D59), all in AVX2 (D54, D55).
    (`every_smooth_length_matches_the_direct_sum`, `forward_then_inverse_returns_the_signal` and
    `a_mixed_plan_has_no_class_and_the_class_functions_refuse_it` in `tests/mixed.rs`; a vector stage equals the scalar one bit for bit: `a_vector_stage_equals_the_scalar_stage_bit_for_bit` in `src/mixed.rs`)
*   **CFFT-15** `[done]` `ComplexFft::new(n)` makes a plan for every `n >= 1`. A length with a prime factor
    above 7 runs Bluestein's algorithm (D45): the chirp `exp(-i pi k^2 / N)` (`k^2 mod 2N` in `u64`, so no
    overflow), a circular convolution of the padded length `L >= 2N - 1`, with the plan of CFFT-1 (a power of two) or of
    CFFT-14 (a smooth length that `padded_len` estimates to be faster, D64: 24 for 11, 201600 for 100003,
    282240 for 140009; 2048 for 1009), and the spectrum of the kernel made once in `new`. Both directions and all three
    scales match the direct sum in every bin (error below `1e-9 * N`) for every such length from 11 to
    300 and in sample bins for 46349, 65537 and 11*13*17*19*23; `fwd` then `inv` and `fwd0` then `invn`
    give back the input for 11, 13, 22, 101, 1009, 10007 and 100003; the prime 1000003 runs in under
    10 s in a debug build. `scratch_len()` is `2 L` for such a plan (ERR-2; for 11 it is 48); it has no class
    (`kernel()` is `None`) and `isa()` is that of the inner transform. Speed: a `[gap]`: 1.2x to 1.8x the time of RustFFT
    from N = 101, 8x to 15x at N = 11, 13 and 22 (B35); the smooth padding takes 0.32x to 0.9x of the time with the power of two
    where it applies (B50).
    (`every_length_with_a_large_prime_factor_matches_the_direct_sum`,
    `large_lengths_with_big_index_products`, `forward_then_inverse_returns_the_signal`,
    `a_prime_of_a_million_is_fast`, `zero_is_refused_and_wrong_buffers_change_nothing`,
    `a_smooth_padded_length_matches_the_direct_sum_and_round_trips` in `tests/bluestein.rs`;
    `the_padded_length_is_a_power_of_two_or_a_smooth_length_with_a_smaller_estimate` in `src/bluestein.rs`)
*   **CFFT-16** `[done]` `ComplexFft::with_threads(t)` returns the plan as a two-phase transform on `t`
    threads where that is faster (B32): for `t >= ComplexFft::min_threads(n)` (D117, B71; D149, B98: 4 at 2^16, 5 at 2^17, 3 at
    2^18, 2 from 2^19; none below `ComplexFft::THREADS_MIN_LEN`, 2^16), for
    `t = 1` inside `ComplexFft::SERIAL_TWO_PHASE_LEN` (2^20 to 2^22); any other length, a plan that is not a power of
    two of 4 or more, and `t = 0` stay the plain plan. `with_threads_from(t, min_len)` makes it for any
    `t >= 1` and length from `min_len`; `threads()` returns `t` (1 for a plain plan) and `is_two_phase()`
    tells the two apart. The transform splits `N = R M` into `R` transforms of length `M` and `M` of
    length `R`, run in tiles of a few strips that stay in the cache with the stages of the plan's instruction set
    and class (a plan of `new`: the class `new` picks for the tile length, D111), the twiddle factors and the scale applied between them; the strips go to `t` threads
    (`std::thread::scope`, no dependency, D48; both phases in one scope with a barrier between them and shared pointers to the data, D107; the threads are
    kept with the plan, started on its first call, and on Linux and Windows each runs on a core of its own inside the
    CPUs the caller may use, D108; the cores are chosen one from each group that shares the last cache in turn and
    given out group by group, D110). `process` keeps its signature and scratch
    length. The result is the DFT in both directions and all scales, in every bin, for every length 4 to
    2^11 with 1, 2, 3, 4, 7 and 64 threads, and in sample bins for every length 2^12 to 2^22 with the
    shapes of the table, and at 2^19 with 4 threads, where `fwd` then `inv` gives back the input; every
    class works; a threaded plan can be shared between threads and cloned. Speed (B32): 1.15x to 2.80x the
    plain plan at 2^19 with 2 to 12 threads, 1.93x to 5.26x at 2^20; one thread 1.17x at 2^20, 1.33x at 2^21,
    1.27x at 2^22; below 2^19 it loses. One scope for both phases (D107): 0.87x to 0.88x of the earlier time at 2^19 and
    2^20 on 12 threads, 0.98x at 2^21 (B59). Kept threads on their own cores (D108): 0.64x at 2^20 and 0.80x at 2^21 on
    12 threads, 0.62x to 0.97x on 4 and 0.68x to 0.89x on 24 (B60); cores chosen across the cache groups (D110): 0.66x to 0.77x of
    that on 4 threads from 2^20, 1.06x at 2^19, 12 and 24 threads within the noise (B62). Tiles of a plan of `new` with the class of their length (D111): one thread
    0.85x to 0.91x of the earlier time at 2^20 to 2^22, 4 threads 0.81x to 0.92x, 12 and 24 threads within the noise
    (B64; `the_tiles_of_a_new_plan_take_the_class_of_their_length` in `src/threads.rs`). Strips placed by the
    buffers' address (D112): from 2^21 on x86-64 the rows of each strip start on a 64-byte line and are written with
    non-temporal stores and an `sfence` before the barrier; below 2^21 on one thread they start 16 bytes past a line,
    with plain stores; the result is the same for every placement of the buffers
    (`every_alignment_of_the_buffers_gives_the_dft` in `tests/threads.rs`: every bin against the direct sum up to
    2^12, 2^20 and 2^21 against the plain plan and sample bins against the direct sum;
    `a_streamed_row_is_the_plain_row` and `the_strips_start_where_the_rows_fall_on_the_line` in `src/threads.rs`).
    Speed: 0.65x to 0.90x of the earlier time from 2^21 on 1, 4 and 12 threads; 2^19 and 2^20 with a buffer 16 bytes
    past a line within the noise, with a buffer on a line on one thread 0.73x at 2^19 and 0.76x at 2^20 (B65).
    Phase 2's twiddle factors two at a time with AVX2 (D113): one thread 0.85x to 0.93x of the earlier time at 2^19
    to 2^22, the real FFT forward 0.92x from 2^21, 4 threads 0.84x to 0.99x (B66;
    `the_avx_twiddle_column_is_the_scalar_one` in `src/threads.rs`). 2^19 on two or more threads ran in strips of 16
    with `M = 2^9` (D115, B69), and runs the C++ library's strips of 4 with `M = 2^10` again since the strided copies
    are tight loops (D150): where the rows start on a 64-byte line, whole strips of 4 values, and of 8 and 16 values
    with at most one thread per core, are copied with a loop of a fixed width; 2^19 on 2 to 24 threads 0.84x to 0.94x
    of the earlier time, 2^18 from 3 threads 0.86x to 0.94x, 2^22 from 2 threads 0.88x to 0.96x (B100;
    `two_to_the_19_on_threads_runs_in_strips_of_4` and `the_tight_copies_of_8_values_keep_the_bits_of_the_slice_copies`
    in `src/threads.rs`) From 2^21 the streamed stores of whole strips go through the same kind of loop
    (D151): 2^22 on 2 and 3 threads 0.92x of the earlier time (B101;
    `the_tight_streamed_copies_keep_the_bits_of_the_streamed_rows` in `src/threads.rs`). Threads below 2^19 (D117): 2^16 and 2^17
    from 6 threads take 0.68x to 0.90x of the plain plan's time, 2^18 from 3 threads 0.42x to 0.86x, the real FFT at
    2^18 and 2^19 0.60x to 0.84x (its own minimum: 2^18, `RealFft::min_threads`, D118) (B71; `with_threads_chooses_where_two_phase_pays` and
    `the_new_threaded_lengths_below_2_19_match_the_direct_sum_and_round_trip` in `tests/threads.rs`). The pool is tested in `src/pool.rs` (every index once per call,
    a pool shared between threads, a panic, and on Linux the threads on disjoint cores inside the caller's CPUs).
    The kept threads, the caller and the barrier between the phases spin for up to 50 us before they sleep or yield
    (D148; `calls_after_the_threads_fell_asleep_and_while_they_spin_run_every_index` in `src/pool.rs`,
    `a_thread_that_reaches_the_barrier_late_is_waited_for` in `src/threads.rs`), and below 2^21 a plan on several threads
    with at most 2^18 values per thread starts its strips where the rows fall on a 64-byte line, with the work space at
    the data's place in a line (`every_alignment_of_the_buffers_gives_the_dft`, now also 2^20 on 2 and 4 threads).
    Speed: 0.55x to 0.90x of the earlier time on several threads at 2^16 to 2^18, 0.88x to 0.97x at 2^21 and 2^22 (B97).
    (`every_length_matches_the_direct_sum_in_both_directions_and_all_scales`,
    `every_shape_of_the_table_matches_the_direct_sum`, `every_class_works_in_a_threaded_plan`,
    `large_threaded_transform_matches_the_direct_sum_and_round_trips`,
    `with_threads_chooses_where_two_phase_pays`, `a_plan_that_cannot_be_two_phase_stays_plain`,
    `a_threaded_plan_can_be_shared_between_threads` in `tests/threads.rs`)
*   **CFFT-17** `[done]` A plan from `ComplexFft::new` for the length 2, 4, 8 or 16 (32 too with AVX2, see below) runs a straight-line
    transform (D49) in place of the stages: the same DFT, in both directions and all three scales, in every
    bin (error below `1e-12 * N`), equal to the stages of every class up to rounding, with the scratch
    buffer left unused but still of length `len()` and still checked. A plan from `with_kernel` or
    `with_kernel_isa` runs the stages, as before. Speed (B33): 5.3 ns (2), 6.0 ns (4), 12.4 ns (8) and
    24.5 ns (16) against 19.3, 22.5, 28.0 and 32.4 ns for the stages, and 2.8, 5.9, 9.7 and 13.9 ns for RustFFT.
    With AVX2 (`Isa::detect`), 16 and 32 run a register transform instead (D58, `avx2::small_dft`; the same DFT, rounding
    differs from the stages in the last bits): 13.7 ns and 30.6 ns against 23.5 ns and 92 ns before (B43; C++ 14.2 and 29.2 ns,
    RustFFT 13.8 and 27.1 ns, same machine). With AVX2, 64 and 128 run the two stages of their class (`Dif8`, `Dif16`)
    in one function, with a work array on the stack (D138, `avx2::dif8_64`, `avx2::dif16_128`): the bits of the
    `with_kernel_isa` plan of that class, 0.80x and 0.72x of the time of the stages one by one (B86;
    `new_64_and_128_keep_the_bits_of_their_class` in `tests/dft.rs`).
    (`lengths_2_to_32_match_the_direct_sum_in_both_directions_and_all_scales`,
    `they_agree_with_the_stages_of_every_class`, `the_round_trip_and_the_scratch_buffer_are_unchanged` in
    `tests/small.rs`)
*   **CFFT-18** `[done]` `ComplexFft::new(n)` makes the plan of `with_threads(1)` (CFFT-16): for a power of two from
    2^19 to 2^22 it is the two-phase transform on one thread (`is_two_phase()` is true, `threads()` is 1),
    for every other length the plain plan. The result is the DFT as before (CFFT-2, CFFT-3), and `RealFft` and `RealDct`,
    which plan their inner transform with `new`, get it for N/2 in that range. Plans from `with_kernel`,
    `with_kernel_isa` and `with_tuning` stay plain. Speed: 1.17x to 1.33x for the complex transform from 2^20 (B32), 1.19x at 2^19 (B41); the real FFT of
    2^21 to 2^23 takes 0.69 to 0.84 of its earlier time (B34). These are Ryzen 9 3900X figures; on a Core i7-1165G7 the
    two-phase plan takes 1.30x to 1.61x of the time of the plain plan in the whole range (B81, D129).
    (`new_runs_the_two_phase_transform_on_one_thread_where_it_pays`,
    `the_real_fft_of_two_to_the_21_uses_it_and_matches_the_direct_sum`, `two_to_the_19_on_one_thread_matches_the_direct_sum` in `tests/threads.rs`)
*   **CFFT-19** `[done]` `ComplexFft::new(n)` (and `with_threads(t)` for `t >= 1`) for a length that is not a power of two, has no
    prime factor above 7, lies in `ComplexFft::MIXED_TWO_PHASE_LEN` (2^19 + 1 to 16,000,000) and runs on AVX2 makes a two-phase plan on one
    thread (D60: `N = R M`, the plans of length `M` and `R` on tiles of 4 rows; `is_two_phase()` is true, `threads()` is 1). The result is
    the DFT as before (CFFT-2, CFFT-3), including the scales and `process_from` (`RealFft` of an even length whose half is in the range);
    it differs from the plain plan by rounding only. `with_threads(0)` gives the plain plan. Speed: 0.67x of the plain time at 10^6, 0.65x to
    0.89x from 540,000 to 16,000,000 (B46, B47, B48). The split avoids a factor that is a multiple of 256 (D62); a length with no such
    split (3 * 2^20) stays on the plain plan. Phase 2 uses `avx2::twiddle_row` on AVX2 (D61).
    (`every_split_matches_the_direct_sum_in_both_directions_and_all_scales`, `new_runs_it_in_its_range_and_only_there`,
    `large_lengths_match_the_direct_sum_and_round_trip`,
    `the_real_fft_of_two_million_reads_the_input_in_phase_1_and_matches_the_direct_sum` in `tests/two_mixed.rs`,
    `the_twiddle_row_equals_the_scalar_product_bit_for_bit` in `src/avx2.rs`,
    `the_split_is_the_largest_divisor_up_to_the_root_without_a_stride_of_4_kib` in `src/two_mixed.rs`)
*   **CFFT-20** `[done]` `ComplexFft::with_isa(n, isa)` makes the plan of `new(n)` for a power of two or a length with only the prime factors
    2, 3, 5 and 7, with the instruction set `isa`: `Scalar`, `Sse2`, `Neon` or `Avx2` (D65). Every set that the CPU has gives, for a mixed
    length, the same bits as `Scalar`, in both directions, with and without a scale, and the DFT of CFFT-2 and CFFT-3. It returns
    `IsaUnavailable(isa)` for a set that the CPU lacks and for `Avx2Fma` with a mixed length (D54), and `UnsupportedLength(n)` for 0 and for a length with a
    prime factor above 7. A mixed plan from `with_isa` in the range of CFFT-19 is two-phase only with `Avx2`. The NEON stages are not
    chosen by `new` (D34) and were not run on an ARM CPU for this entry: the test runs them on AArch64 only (CI).
    Speed with `Sse2`: 0.83x to 0.9x of the time of `Scalar` from 48 to 10^5, 1.00x at 10^6 (B51). (`every_instruction_set_gives_the_scalar_bits_for_a_mixed_length` in
    `tests/mixed.rs`, `a_vector_stage_equals_the_scalar_stage_bit_for_bit` in `src/mixed.rs`)
*   **CFFT-2** `[done]` A forward transform replaces `x` by its spectrum
    `X[k] = sum over j of x[j] * exp(-2 pi i j k / N)`, before scaling. It matches the direct sum
    with an error below `1e-9 * N`. (`forward_matches_the_direct_sum`)
*   **CFFT-3** `[done]` An inverse transform is the same sum with `exp(+...)`, before scaling.
    (`inverse_matches_the_direct_sum`, lengths 1 to 2^10)
*   **CFFT-4** `[done]` Forward followed by inverse gives back the input when the scales of the two
    fit: `fwd` then `inv`, or `fwd0` then `invn`. (`fwd_then_inv_returns_the_signal`, lengths 1 to
    2^16)
*   **CFFT-5** `[done]` Scales are those of the C++ library (its CFFT-4):

    | Method          | Direction | Scale     |
    | --------------- | --------- | --------- |
    | `fwd_alloc`     | forward   | 1/N       |
    | `fwd0_alloc`    | forward   | none      |
    | `fwdu_alloc`    | forward   | 1/sqrt(N) |
    | `inv_alloc`     | inverse   | none      |
    | `invu_alloc`    | inverse   | 1/sqrt(N) |
    | `invn_alloc`    | inverse   | 1/N       |

    `process(x, scratch, Direction, Scale)` takes the direction and the scale as arguments; the
    methods above are shortcuts for it. The last stage of the transform applies the scale (D21);
    the result has the bits of the unscaled one times the factor, for every class, instruction
    set and both directions, lengths 1 to 2^11. (`the_scales_are_those_of_the_cpp_library`,
    `a_scaled_transform_has_the_bits_of_the_unscaled_one_times_the_factor`)
*   **CFFT-6** `[done]` A pure tone with `f` cycles over the length gives a spectrum with the value 1
    in bin `f` and 0 elsewhere after `fwd`. (`a_pure_tone_lands_in_one_bin`)
*   **CFFT-7** `[done]` A plan holds only read-only data (the twiddle factors), is `Send + Sync` and
    can be used from several threads at the same time, each with its own buffers. This differs from
    the C++ library (its FAC-6). (`a_plan_can_be_shared_between_threads`)
*   **CFFT-8** `[done]` `process` needs a scratch buffer of `scratch_len()` elements: `N`, and from
    `ComplexFft::SCRATCH_PAD_MIN` (2048) `N + ComplexFft::SCRATCH_PAD` (64) for a plan that is not
    Bluestein (D124). With those extra values the stages work in `N` of them that start 512 to 3584 bytes
    off the 4 KB grid of the data, and for a two-phase plan on several threads also at the data's place in a 64-byte
    line (D148; `the_line_work_offset_keeps_the_place_in_the_line` in `src/lib.rs`); a buffer of exactly `N` values is accepted too, without that placement,
    and every placement gives the same bits (`a_padded_scratch_gives_the_same_bits_wherever_it_lies` in
    `tests/dft.rs`, `the_work_offset_moves_the_scratch_off_the_4k_grid` in `src/lib.rs`).
    The content of the scratch buffer on entry and on return is not defined, and one buffer can be
    reused for any number of calls. The `*_alloc` methods allocate one per call.
    (`one_scratch_buffer_serves_many_calls`)
*   **CFFT-9** `[done]` `Complex` has the memory layout of `OTFFT::complex_t` of the C++ library:
    16 bytes, `re` first. A buffer can be handed to C++ code without copying.
    (`complex_has_the_layout_of_the_cpp_complex_t`)
*   **CFFT-10** `[built]` No allocation in `process`, and no `unsafe` code except in `src/avx2.rs`
    and `src/avx512.rs` (CFFT-13).
*   **CFFT-12** `[done]` The algorithm class is chosen with `ComplexFft::with_kernel(n, Kernel)`;
    `kernel()` returns it (`None` for a mixed-radix plan). `ComplexFft::new(n)` uses `Kernel::default_for_isa(n, Isa::detect())` (D23): `Dif4` with AVX2 or SSE2
    up to 2^19, `Dif8` otherwise (D40); with AVX2, 2^6 and 2^9 take `Dif8` (D119) and 2^7 `Dif16` (D120:
    `the_default_class_depends_on_the_instruction_set_and_the_length` in `tests/dft.rs`); with `Avx512`, `Dif8` from 2^6 except `Dif16` at 2^7 (D154, D155, same test). With AVX2, `new` plans
    2^15 with `Dif8`, where `default_for_isa` stays `Dif4`; plans held by other plans (the half plan of `RealFft`,
    Bluestein's inner plan, the parts of mixed and two-phase plans) and `with_tuning` without an entry keep
    `default_for_isa` (D145: `new_takes_dif8_at_2_15_with_avx2`). A `Dif8` plan with AVX2 from 16,
    and a `Dif16` plan from 32, to 2^16 keeps a table for its first stage, its rows padded by 8 values (D135: `the_first_stage_table_is_filled_where_its_stage_runs`
    in `src/lib.rs`); above that it builds those factors from the plan's table
    (`dif8_and_dif16_above_the_first_stage_table_match_the_direct_sum`). Every
    class (`Kernel::ALL`: `Dif4`, `Dif8`, `Dif16`, `Dit4`, `Dit8`, `Dit16`) gives the result of CFFT-2 and CFFT-3 in every bin, for lengths 1 to
    2^11, and in a spread of bins up to 2^15; a length that is not a power of two is refused for
    every class (`with_kernel`). (`every_kernel_matches_the_direct_sum`,
    `large_lengths_of_every_log2_remainder_match_the_direct_sum`,
    `new_uses_the_default_kernel_and_with_kernel_refuses_bad_lengths`,
    `the_default_class_depends_on_the_instruction_set_and_the_length`)
*   **CFFT-21** `[done]` A `Dif` class whose stages would leave the result in the work space (an odd
    number of stages) runs its last stage in place in the data instead, with no copy back, where that
    stage has an in-place form: the radix-2 last stage with every instruction set, the radix-4 and radix-8
    last stages with AVX2 (D136). The result keeps the bits of the scalar stages, with a work space of
    `len()` or of `scratch_len()` values (`the_last_stage_in_place_keeps_the_scalar_bits` in `tests/dft.rs`).
    With AVX2 and an even stride the radix-2 last stage, in place or not, runs in vectors and keeps the
    scalar bits too (D140, `the_avx2_radix2_last_stage_keeps_the_scalar_bits`).
*   **CFFT-13** `[done]` The instruction set of the stages is `Isa::Scalar`, `Isa::Sse2` (D28), `Isa::Neon` (D34, AArch64 only),
    `Isa::Avx2`, `Isa::Avx2Fma` (AVX2 and FMA, D24) or `Isa::Avx512` (AVX2 and AVX-512 F, DQ and VL, D153). `with_kernel_isa(n, kernel, isa)` picks it and returns
    `Error::IsaUnavailable(isa)` if the CPU lacks it; `new` and `with_kernel` use `Isa::detect()`
    (`Avx512`, else `Avx2`, else `Sse2`, else `Scalar`, D40, D155; never `Neon` or `Avx2Fma`); `with_tuning` too, except that
    an `avx2fma` entry of the table gives `Avx2Fma` (TUN-4, D130); `isa()` returns it. `Isa::Sse2`, `Isa::Neon`, `Isa::Avx2` and `Isa::Avx512` give the same bits as
    `Isa::Scalar` for every class and both directions, lengths 1 to 2^11; `Isa::Avx2Fma` differs
    from them by rounding only (below 1e-13 of the largest value); both give the result of CFFT-2
    and CFFT-3. `Isa::Avx2Fma` is not the bits of `Isa::Avx2` (the fused multiply-add is used). Every class
    has vectorised stages (D17, D18, D19, D25, D26, D27); the radix-2 stage and a stage with a
    single butterfly stay scalar. `Isa::Sse2` has stages for every class, like `Isa::Avx2`, except the radix-2 stage
    (`Kernel::has_sse2`, D28 to D33). `Isa::Neon` has stages for every class except the radix-2 stage (`Kernel::has_neon`, D34 to D39); it
    is available on AArch64 only. `Isa::Avx512` runs the stages of `Isa::Avx2` compiled with AVX-512 (D153), and the middle stages of
    `Dif8` (stride 4 and more) on 512-bit vectors (D154); from 2^12 to 2^20, plain and on 1 and 3 threads, every class gives the bits
    of `Isa::Avx2` and the direct sum at sampled bins (`avx512_has_the_avx2_bits_and_the_direct_sum_at_long_lengths`,
    `radix8_mid_has_the_bits_of_the_avx2_stage` in `src/avx512.rs`); `with_isa` gives a mixed-radix plan with it too
    (`every_instruction_set_gives_the_scalar_bits_for_a_mixed_length` in `tests/mixed.rs`). The first stage (stride 1) of `Dif4` and `Dif8` is
    vectorised too (D20), that of `Dif16` is not. (`every_isa_matches_the_direct_sum_and_the_scalar_bits`,
    `an_unavailable_isa_is_refused_and_detect_is_available`,
    `avx2_fma_is_a_different_instruction_set_that_detect_does_not_choose`,
    `sse2_is_available_on_x86_64_and_detect_chooses_it_only_without_avx2`,
    `avx512_needs_avx2_and_detect_chooses_it_where_available`,
    `detect_chooses_avx512_then_avx2_then_sse2_then_scalar` (unit test in `src/lib.rs`),
    `neon_is_available_on_aarch64_and_detect_does_not_choose_it`)
*   **CFFT-11** `[gap]` Speed: right is at least as fast as the C++ library at the same length. With
    the default class (AVX2) a forward transform takes 0.84x to 2.19x the time of the C++ library
    (2.0x at 2^20 and above) and 0.91x to 2.27x that of RustFFT (`docs/benchmarks.md`, B15; one
    CPU, lengths 16 and up).

In the C++ library
------------------

*   Same names and scales: `fwd` divides by N, `inv` does not (kept, D2).
*   The C++ object owns the work buffer and must not be shared; here the caller brings it (D3).
*   The C++ `fwd`/`inv` take `complex_vector` of the right length without checking; here the length
    is checked (`errors.md`).

Decided
-------

*   D2, D3, D5, D8, D9, D10, D12, D13; the AVX-512 set D153, D154, D155.

Questions
---------

