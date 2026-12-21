Benchmark app
=============

`otfft-bench`: a desktop application that runs the `otfft-rs` benchmark on the user's machine, shows
the result, optionally compares it with the C++ OTFFT, RustFFT and FFTW, and writes a **profile file**
that the user can send to us. The profiles are how we learn what `otfft-rs` does on CPUs we do not own
(README steps 4 and 8: the best class and instruction set differ between CPUs, D12). Installers are
built for Windows, Linux and macOS.

Built (D73 to D89): the workspace, the measuring code, the machine summary, the profile file, a command line
and a window with the *Quick*, *Standard*, *Profile* and custom runs, the comparison with RustFFT, the C++ OTFFT
and FFTW, and installers for the three systems. What each rule still lacks is in its own text. The measuring method is that of
`benches/four_way.rs` (B-series in `docs/benchmarks.md`), which is itself that of the C++ benchmark
of the fork, so the numbers of the app and of `cargo bench` can be put next to each other.

Rules
-----

### Running

*   **UI-1** `[built]` The app has a window with: the machine summary (UI-9), the choice of what to
    run (UI-2, UI-3), a start and a cancel button, progress (the length and library being measured, a
    bar, the time left as an estimate), and the results (UI-6). The window stays responsive while
    the measurement runs on its own thread (UI-5); cancel stops within one sample (about 2 ms plus
    one transform) and keeps the results so far.
    **Built:** The window is `otfft-bench` without arguments (`bench-app/src/app.rs`, `egui`, D74): machine summary, the preset (Quick, Standard or Profile), *Start* and *Cancel*, a progress bar, the results as a chart (`egui_plot`, one line per library) and a table. Cancel is looked at before every sample; the interrupted measurement gives no row and the finished ones are kept (`cancel_stops_before_the_next_sample`, `a_set_flag_runs_nothing`, `a_cancel_stops_inside_a_job`, `a_cancelled_run_keeps_what_it_has`); planning (`FFTW_MEASURE` most of all) is not interrupted. The results appear length by length (`a_live_run_hands_out_the_rows_of_each_job`, `results_are_there_before_the_run_ends`). The bar and the time left go by an estimated cost per length (D83; `a_job_weighs_more_when_it_is_longer`, `the_time_left_follows_the_share_of_the_work`). From a minute left on, the window and the command line (`run`, after each length) also show the local time the run is done at, `about 12 min left · done around 14:32`, with `tomorrow` past midnight (D99, `bench-app/src/clock.rs`: the time zone from `localtime_r` on Linux and macOS, `GetLocalTime` on Windows; `the_end_is_rounded_to_the_minute_and_may_be_tomorrow`, `the_system_tells_the_time_of_day`). Frames are drawn without a window system in `the_window_draws_when_idle`, `a_run_reaches_results_and_the_review_then_a_saved_file` and `cancel_keeps_the_results_so_far`; the window was opened and looked at once, on Windows only.
*   **UI-2** `[built]` Three presets and a custom form. *Quick* (under 1 minute): complex forward,
    powers of two 2^4 to 2^20 in steps of two, `ComplexFft::new` only. *Standard* (a few minutes):
    complex and real, power-of-two lengths 2^4 to 2^22, a set of smooth lengths and a few primes, all
    classes of the instruction set chosen by `Isa::detect()` (UI-4). *Profile* (up to about 15
    minutes): Standard plus every instruction set the CPU can run, every class and one to all
    threads (UI-4); this is what a profile file for us should come from. Custom: kinds, lengths,
    libraries, threads, repeats.
    **Built:** *Quick* and *Standard*. Standard is complex at 2^4 to 2^22, nine smooth lengths (12 to 10^6) and six primes (11 to 100003), and real at 2^4 to 2^22 and seven other even lengths (24 to 200006), with every class on `Isa::detect()` at the powers of two. The *Profile* preset has the jobs of Standard on every instruction set and with threads (UI-4, D82). *Custom* is a form in the window (D84): kinds, lengths (`16, 1000, 2^10..2^20`, up to 2^26; the real transform gets the even ones), every class, every instruction set, RustFFT / `realfft` on or off (C++ OTFFT and FFTW keep their own switches, UI-7), thread counts and the number of samples; the command line has no custom run. (`bench-core/tests/custom.rs`, `a_custom_run_measures_what_the_form_says`) Run time of Profile: B53. (`the_profile_preset_has_the_jobs_of_standard_and_a_wider_scope` in `bench-core/tests/profile_preset.rs`) (`the_standard_preset_has_the_lengths_of_the_spec`, `a_complex_job_times_new_every_class_and_rustfft`, `smooth_and_prime_lengths_have_no_classes_and_are_right`, `a_real_job_checks_against_realfft_and_times_the_classes`, `without_classes_a_job_has_only_new_and_the_other_library`)
*   **UI-3** `[built]` The measuring method is that of `four_way`: one forward unnormalised
    transform, plan built beforehand, resident input (refilled every 64 runs where the transform is
    in place), the median of 7 samples of at least 2 ms, every result first checked against the
    reference (RustFFT, or `realfft` for real input) and **dropped from the timing and marked wrong** if
    its relative error over all bins (root of the summed squared differences, divided by that of the
    reference) is `1e-9` or more. The app and `four_way` share the
    measuring code (UI-18), so they cannot drift apart.
    **Built:** Complex forward against RustFFT and real forward against `realfft` (N / 2 + 1 bins; otfft-rs writes N and the first half is compared), for `new` and for every class (`a_wrong_result_is_not_correct_and_a_right_one_is`, `measure_gives_seven_sorted_samples_and_flags_noise`, and the job tests of UI-2); FFTW and C++ OTFFT are checked against the same reference (UI-7). The timing loop, the input data and the error measure are in `bench-measure/`, which the app and `four_way` both use (D85; `the_input_is_the_same_in_every_version`). `four_way` checks its real transforms against FFTW and stops at a wrong result instead of marking it.
*   **UI-4** `[built]` The app times what the library offers, not only what `new` chooses: for each
    length, every `Kernel` class (CFFT-12) on every `Isa` that `Isa::is_available` says the CPU
    can run (`Scalar`, `Sse2`, `Avx2`, `Avx2Fma` and, on a CPU with AVX-512, `Avx512` (D153) on x86-64, with no change to the app or to the profile format; `Scalar`, `Neon` on AArch64), `ComplexFft::new`
    (what a caller gets), and `with_threads(t)` (CFFT-16) for the thread counts chosen. This is the
    data `ffttune` produces (TUN-5) and more, so a profile can be turned into a tuning table (TUN-1)
    for that CPU.
    **Built:** On the instruction set that `Isa::detect()` returns only: `new` (`class: None` in the profile) and each of the six classes (`class: Some`) at powers of two, complex and real. With the *Profile* preset (`--preset profile`, D82), also every instruction set that `Isa::is_available` allows (`Scalar`, `Sse2`, `Avx2`, `Avx2Fma` here): each class at the powers of two, complex and real, and for the sets other than the detected one a row of the default class (`ComplexFft::with_isa`, class `null`, complex, lengths that set can plan: a mixed length has none for `Avx2Fma`, D54; a length with a large prime factor has none), and `ComplexFft::new(n).with_threads(t)` for `t` = 2, 4, 8 ... below the number of logical CPUs and that number, at powers of two from `ComplexFft::THREADS_MIN_LEN` (2^19; 2^16 since D117) up, as rows with `threads: t`; the real transform from `RealFft::THREADS_MIN_LEN` (2^18, D118); otfft-rs has a row only for a count with which `with_threads` makes a two-phase plan (`ComplexFft::min_threads`, `RealFft::min_threads`). Every row is checked like the others. The window's main table and chart keep showing the detected instruction set on one thread; two folded tables show the fastest class on each instruction set and the threads with their speed-up. (`every_available_instruction_set_gets_its_default_row_and_every_class`, `an_instruction_set_that_cannot_plan_a_length_gives_no_row_and_the_others_still_do`, `thread_counts_are_powers_of_two_below_the_cpu_count_and_the_count_itself`, `thread_rows_are_checked_and_carry_their_thread_count`, `a_run_has_thread_rows_only_at_long_powers_of_two_and_keeps_the_pin_setting`.) On the threads (D86), at the same lengths and counts: with classes every class on the detected instruction set, with all sets the default class on the others, and the C++ OTFFT and FFTW where loaded (FFTW only with its threads library); the folded table has a line per series. Run time with both libraries: B54. (`with_classes_every_class_is_timed_on_the_threads`, `with_all_instruction_sets_each_gets_its_default_class_on_the_threads`, `a_run_with_threads_has_a_row_of_the_library_for_the_count` in `cpp.rs` and `fftw.rs`, `a_plan_on_two_threads_gives_the_transform_of_one`, `a_plan_on_two_threads_matches_the_direct_sum_also_after_fftw_was_dropped`, `the_threads_table_keeps_classes_sets_and_libraries_apart`.) The real transform on threads (D98): `RealFft::new(n).with_threads(t)` and, with classes, every class on the detected instruction set, at powers of two from 2^20 (its complex transform has half the length); the custom form accepts threads with such a length; FFTW's real transform on the same counts where its threads library is loaded (D101, B56), and the C++ OTFFT's (`otfft_c_real_create_threads`, D102, B57). (`real_thread_rows_start_at_twice_the_complex_length`, `a_run_has_real_thread_rows_too`, `a_real_form_with_threads_needs_twice_the_complex_length`, `a_real_plan_on_two_threads_matches_the_direct_sum` and `a_real_run_with_threads_has_a_row_of_fftw_for_the_count` in `fftw.rs`, `a_real_plan_on_two_threads_gives_the_transform_of_one_and_the_direct_sum` and `a_real_run_with_threads_has_a_row_of_the_library_for_the_count` in `cpp.rs`.) Lengths that are not powers of two have no classes, so their default row is all there is per instruction set.
*   **UI-5** `[built]` Honest measurement conditions: the app runs benchmarks one at a time, in a
    release build, with no other work in the process. By default (D76) the measuring thread pins itself to
    the logical CPU it is on and raises its own priority for the length of the run, then puts both back;
    nothing else is changed (not the process, other threads, other programs or the power settings), and the
    window and the command line (`--no-pin`) can turn it off. It records the things that spoil a number:
    whether it could pin and raise, the logical CPU used, AC or battery power, the power plan or governor
    where the OS says it, the number of logical CPUs the process may use. A measurement whose 7 samples,
    without the smallest and the largest, differ by more than 10% of the median is marked noisy and offered
    again at the end.
    **Pinning and threads (D82):** the rows with more than one thread are measured with the pin and the raised priority let go (a pinned thread would keep its workers on one CPU, at least on Linux, where threads inherit the mask), and both are put back afterwards; `pinned_cpu` in the profile is the one of the first pin. Those rows are noisier for it.
    **Built:** Windows: affinity mask and thread priority; Linux: `sched_setaffinity` (no priority: it needs a privilege); macOS: the user-interactive quality-of-service class (no pinning). Tested on Windows only (`windows_pins_to_one_cpu_and_gives_everything_back`, `the_guard_reports_what_it_did_and_a_transform_still_runs`; the Linux test `linux_pins_to_one_cpu_and_gives_the_affinity_back` runs in CI). The noisy rule: `measure_gives_seven_sorted_samples_and_flags_noise`; the profile keys: `the_profile_records_the_pinning_and_old_files_without_it_are_read`. The noisy flag is shown by the window and on stderr. Effect on one Windows machine: B52.
    **Conditions (D91):** `settings.power` in the profile records the power source (`AC`, `battery`, `AC (no battery)`), the plan (Linux: governor, energy preference, platform profile, boost off; Windows: the active power plan by name and battery saver, the *Power saver* plan recognised by its identifier, and the power mode of Settings (an overlay on the plan, D131, only under the *Balanced* plan: under any other plan, such as *Ultimate Performance*, Windows ignores it and answers *Balanced* whatever is set, so the mode is left out, D152: *Balanced*, *Best performance*, *Best power efficiency* or *Better battery* by its identifier, which counts as saving for the last two; an unknown identifier is shown as it is; left out where Windows has no `PowerGetEffectiveOverlayScheme`); macOS: Low Power Mode), whether that setting saves energy, the CPUs the process may use (read before pinning), the kind of the pinned core on a CPU with two kinds (Linux: `cpu_atom`/`cpu_core` lists, else `cpu_capacity`; Windows: the efficiency class of `GetSystemCpuSetInformation`; macOS does not pin), and the thermal throttling events during the run (Linux, Intel `core_throttle_count`; elsewhere none). A value the system does not give is left out. The window shows a line of them above the results and a warning for battery, an energy-saving setting, an efficiency core, throttling, and fewer allowed CPUs than the machine has; the command line prints the same on stderr. The Linux governor alone does not count as saving (`powersave` is the default of the Intel and AMD drivers). Tests: `the_linux_power_source_is_ac_unless_a_battery_discharges_without_mains`, `the_linux_plan_saves_energy_only_by_preference_profile_or_boost`, `the_core_kind_is_known_only_on_a_cpu_with_two_kinds`, `macos_pmset_texts_are_read`, `warnings_name_what_holds_the_cpu_back`, `the_windows_power_mode_is_named_by_its_identifier`, `windows_reports_the_power_mode` (Windows only), `a_linux_tree_gives_source_plan_kind_and_throttling` (`bench-core/src/power.rs`), `the_profile_records_the_pinning_and_old_files_without_it_are_read`. Only the Linux path ran, on a desktop without a battery and with one core kind; the Windows and macOS paths were compiled for their targets. The Windows power mode ran on 2026-12-19 on a Core i7-1165G7 notebook on AC (`power plan Ausbalanciert, power mode Best performance`).
    **Repeat (D92):** after a run with noisy rows the status bar has *Repeat N noisy*: the lengths with a noisy row are measured again with the scope and options of that run, and each new row takes the place of the noisy row with the same kind, length, library, instruction set, class and threads; the other rows of those lengths are measured but not used, and rows that were not noisy stay. The table changes as each length finishes; the message says how many were measured again and how many are still noisy, and the offer stays while some are. The command line does it once with `run --repeat-noisy`. Tests: `noisy_rows_are_measured_again_and_only_they_are_replaced` (`bench-core/tests/profile.rs`), `noisy_rows_can_be_repeated_from_the_window` (`bench-app/src/app.rs`).
    **Clock and speed limit (D97):** while the measuring thread is pinned, the clock of its CPU is read after each length (Linux: `cpuinfo_avg_freq`, else `scaling_cur_freq`; Windows: `CallNtPowerInformation`, which also gives each processor's clock limit). `settings.power` records the largest fall from an earlier peak to a later low (`clock_peak_mhz`, `clock_low_mhz`), so the clock rising at the start of a run is not a fall, and `speed_limited` when Windows reports a limit below the maximum or `pmset -g therm` on an Intel Mac a `CPU_Speed_Limit` below 100. A fall of 15% or more and a speed limit are warned about. Not while the pin is let go for the thread rows (the pinned CPU may then be idle), and not on macOS, which does not pin. Tests: `the_clock_watch_finds_the_largest_fall_after_a_peak_not_the_ramp_up`, `macos_speed_limit_is_read_from_pmset_therm`, `warnings_name_what_holds_the_cpu_back`, `a_linux_tree_gives_source_plan_kind_and_throttling`. Seen on the Ryzen 9 3900X (Ubuntu 26.04.1): a Standard run went from 4350 to 4181 MHz, a 4% fall, no warning. Windows and macOS compiled only; a real fall or limit was not seen.

### Comparison

*   **UI-6** `[built]` Results are a table and a chart per kind (complex, real): time per transform
    and the ratio to `otfft-rs`, by length, one line per library. A ratio above 1 means the other
    library is slower. The same data is exported as CSV (columns as the stdout of `four_way`).
    The wrong results of UI-3 are shown as such, not as a speed.
    **Built:** Complex and real as two views: a chart (log10 ns against log2 N; lines for the powers of two, dots for the other lengths; optionally a line per class), a table with the ratio `rustfft / otfft-rs` (`realfft` for real) and the fastest class with its time; wrong and noisy results are marked. In each row the fastest library's time is bold and the slowest's dimmed, each with a hover text, and a line under the table says so; equal times share a mark, and a row with fewer than two correct times or all of them equal has none (D133, `the_fastest_and_the_slowest_of_a_row_are_marked`). The check box *vs otfft-rs columns* above the chart shows or hides the ratio columns of that table, shown by default, for as long as the window is open (D134, `the_vs_columns_can_be_hidden`). *Bars* instead of *Lines* shows the same medians as grouped bars per length, each library's time divided by that of otfft-rs (D87; `the_bars_are_times_relative_to_otfft_rs_and_draw`). (`the_results_draw_for_a_standard_run_with_classes_and_real_kind` draws the frames.)
    **CSV (D95):** *File > Export CSV...*, `run --csv FILE` and `profile-to-csv FILE [--out CSV]` write every measurement of one run, one line each, with the header `library,kind,category,n,median_ns,isa,class,threads,correct,noisy`: the first five columns are those of `four_way` (the same library names, the categories `pow2`, `smooth` with no prime factor above 7, `prime`, and the median to 0.1 ns), so its tools read the file; lengths of a custom run that are none of these are `other`. A wrong result keeps its line with an empty median and `correct` false. Tests: `categories_are_those_of_four_way` (`bench-core/src/csv.rs`), `the_csv_has_the_columns_of_four_way_and_every_row` (`bench-core/tests/profile.rs`), `the_results_are_exported_as_csv` (`bench-app/src/app.rs`).
*   **UI-7** `[built]` Comparison libraries are optional, each off until it is found, each marked
    in the window as *found (version)* or *not found (why)*:
    *   **RustFFT** and `realfft`: compiled into the app. Always available.
    *   **FFTW** (`libfftw3`): loaded at run time (a system copy, or one that the user points to),
        never linked, never shipped (GPL, D67), so the installer does not contain it and the app starts
        without it (D11 is the same choice for the benchmarks). Where to get one: UI-23. `FFTW_MEASURE`, no planning limit, as `four_way`.
    *   **C++ OTFFT** (the DEWETRON fork): a prebuilt shared library **published by the C++ project** as a
        release artefact (UI-20), loaded at run time. The app downloads it on the user's request (UI-21)
        or uses a copy the user points to; this repository builds no C++.
    A library that is not available costs nothing and does not stop the run.
    **Built (RustFFT, `realfft`, C++ OTFFT, FFTW):** the C++ library is loaded from a path (UI-22) and timed in place, forward, without scale, on one thread (`otfft_c_*_create_threads` with 1 thread, backend `AUTO` unless `--cpp-backend` names one; `AUTO` picks AVX-512 first on a CPU that can run it from `v11.6.0-rc4`, C++ D93, and never before; D126), as `fwd0` of otfft-rs; its result is checked against RustFFT or `realfft` like ours and its rows have `library: "otfft-cpp"`, the backend it used as `isa`, and its version in `libraries`. A length the library has no plan for gives no row. The window has a *C++ OTFFT* row under *Compare with* (UI-24: *Use*, *Get...*, *Choose file...*, the message; as the window opens it loads the newest library downloaded into `<data folder>/cpp/<tag>/` (UI-21) that loads, a release before its pre-releases, and says *Found VERSION (downloaded)*; without one the row stays *Not loaded*, D132, `downloaded_libraries_come_newest_release_first`, `a_downloaded_cpp_library_is_loaded_at_start`; once loaded, a *Backend* choice of the backends this library can run on this CPU, `auto` by default and again after a new library is loaded, which loads the library again with that backend and on an error keeps the old one, D126, `a_cpp_backend_chosen_in_the_window_is_used_and_recorded`) and the results get a line, a column and a ratio for it; the command line has `--cpp-lib FILE` and `--cpp-backend auto|sse2|avx|avx2|avx512|neon` (D126: every plan asks for that backend; an unknown name, a backend the library cannot run on this CPU, or the option without `--cpp-lib` is a bad argument, exit code 2, and nothing runs; the rows' `isa` is the backend the plan really uses, `avx-512` as the library spells it). FFTW (UI-23) is loaded from its own `fftw_*` functions, planned with `FFTW_MEASURE` without a time limit, out of place (it keeps its input), one thread, no scale; complex gives `n` bins, real `n / 2 + 1` (r2c), both compared with RustFFT or `realfft` first; its rows have `library: "fftw"`, no `isa` (FFTW does not say), and its version text (for example `fftw-3.3.5-sse2-avx`, which names the SIMD code it has) in `libraries`. The window has an *FFTW* row of the same form and a line, a column and a ratio for it; the command line has `--fftw` (look for one) and `--fftw-lib FILE`. Thread counts are in UI-4 (D86). FFTW's planning with `FFTW_MEASURE` can take a long time for the longest lengths and cannot be cancelled while it runs.
*   **UI-8** `[built]` A comparison is only between numbers from one run on one machine, as in
    AGENTS.md rule 9. The window and the exports never put in numbers from another machine, and the
    profile (UI-10) has every library's version next to its numbers.
    **Built:** the window holds one profile at a time, so its table, chart and ratios are always of one run on one machine: a new run, or a profile opened with *File > Open profile...* (UI-25), takes the place of what was shown, never joins it; an opened profile says where it came from and warns when it is another machine's. A repeat of noisy rows (D92) is the same machine and run settings, and is not offered for an opened profile. The CSV and the tuning table are made from one profile each. The profile lists every library with its version (`libraries`). Tests: `the_csv_has_the_columns_of_four_way_and_every_row`, `a_profile_round_trips_through_json`. Nothing enforces it for someone who joins exports by hand.

*   **UI-27** `[built]` After a run the app gives **one number for the system**, the *system score* (D156): the
    geometric mean, over the complex and the real transform, of the speed of otfft-rs in MFLOPS (`5 N log2 N / time`
    for the complex transform, half of that for the real one: the usual FFT convention) on one thread, with the
    plan that `new` gives on the instruction set that `Isa::detect()` returned, over the powers of two 2^4 to 2^22.
    Only rows with a right result count; noisy rows stay in (their median of 7 samples is the robust value) and the
    score says how many there were. A kind needs three lengths to have a score; the score of a run that did not cover
    every length of both kinds says it is *partial* and that it compares only with a run over the same lengths (a
    Quick run is partial: complex only, 9 lengths). Higher is better. The window shows it above the results with a
    line of its parts, the command line prints it after the run; it is computed from the rows of the profile, so a
    profile that is opened shows its score too, and the file has no extra key.
    **Built:** `bench-core/src/kpi.rs`. Tests (`bench-core/tests/kpi.rs`): `the_speed_of_a_transform_is_five_n_log_n_over_the_time_and_half_of_that_for_real`, `the_score_of_a_kind_is_the_geometric_mean_of_its_lengths`, `the_score_of_both_kinds_is_the_geometric_mean_of_the_two_and_a_full_run_is_complete`, `only_the_rows_the_score_is_defined_on_count` (other library, class, thread count, instruction set, length that is no power of two or outside 2^4 to 2^22, wrong result), `too_few_lengths_give_no_score_and_a_noisy_length_stays_in_and_is_counted`, `a_real_quick_run_has_a_partial_score_that_says_so`, `the_number_is_written_with_thin_spaces_between_thousands`. The score varies from run to run by the noise of the run: four Standard runs on one machine gave 14 941 to 17 146 (B104); it compares machines only if the runs were under comparable conditions (UI-5). It does not weigh the thread rows or the other libraries.

*   **UI-28** `[built]` A run that ends with a system score (UI-27) shows it in a popup (the number, and its parts)
    that *OK* closes (D157); a cancelled run, a repeat of noisy rows and a run with no score show none. Next to *Start* is
    *Loop*: it runs the same preset again and again, with no pause and no popup in between, until *Stop*; the run
    panel says which run it is and the last score. When the loop is stopped, a popup lists the score of every finished
    run (the run that was stopped does not count) with the least, the mean and the greatest; the spread is the noise
    of the system. A run of the loop with no score ends the loop. The window shows the results of the run in
    progress, and of the last one after the stop.
    **Built:** `bench-app/src/app.rs`. Tests: `a_run_ends_with_a_popup_of_the_score`,
    `a_loop_runs_again_until_stopped_and_then_shows_the_scores`, `the_stats_of_a_loop`.

### Spectrum

*   **UI-29** `[built]` A second view of the window, *Spectrum* (D158), shows what the settings of an FFT channel do to
    a signal: the averaged spectrum and the spectrogram of a test signal, transformed with the real FFT of otfft-rs.
    *Benchmark* and *Spectrum* are chosen in the header; *Spectrum* cannot be chosen during a run, and a run shows the
    benchmark (UI-5: no analysis next to a measurement). The left panel has the **FFT settings**: *Data size* (powers
    of two, 64 to 65536 samples), *Window type* with its highest side lobe in the name (Rectangular -13 dB, Hanning
    -31 dB, Hamming -43 dB, Blackman -58 dB, Blackman-Harris -92 dB, Flat top -93 dB; the periodic windows), *Frequency
    weighting* (Z, A or C of IEC 61672-1, as a gain per bin), *Overlap* (0 to 90 %), *Amplitude spectrum* (Amplitude:
    the peak of a sine on a bin; RMS; Power; PSD: the power over the noise bandwidth of a bin), the scale, dB or
    linear, and the *Frequency axis*, linear or log (D159); below them Δf, the length of a block and the step. Then the **signal**: sample rate (8 to 192 kHz), length
    (up to 10 s), the noise RMS (white, Gaussian, from a fixed seed) and tones, each a sine of an amplitude from one
    frequency to another (a linear sweep when they differ); *Add tone*, a remove button per tone and *Reset*. The
    middle shows the spectrum (averaged over the blocks by their power) above the spectrogram, on one frequency
    axis: both start from the edges of the spectrogram, with y axes of one width, so a frequency is at the same
    place in both, and dragging or zooming one moves the other. On the log axis 0 Hz is left out, the grid has lines
    at 1, 2 and 5 of each decade, and the spectrogram has 1024 columns of equal log width, each the greatest of the
    bins whose centre it holds (or of the one bin under its middle where it is narrower than a bin). The spectrogram is always in dB, time upwards, its colours a one-hue ramp from the surface (the *Range*
    below its greatest value, 100 dB at first) to the strongest step, with the two ends written beside a strip of the
    ramp; drawn from at most 1024 bins by 512 blocks, each cell the greatest value it stands for. Hovering names the
    frequency and the value, and in the spectrogram the time. The analysis runs on its own thread; a change while one
    runs is analysed after it, and the last result stays until then. A signal shorter than one block says so.
    **Built:** `bench-core/src/spectrum.rs` (no window) and `bench-app/src/spectrum_view.rs`; `style::frequency` and
    `style::heat`. Tests (`bench-core/tests/spectrum.rs`): `the_spectrum_of_a_block_is_the_direct_sum_scaled` (every
    window, against the direct sum), `a_sine_on_a_bin_reads_its_amplitude_with_every_window`,
    `the_psd_of_a_rectangular_block_sums_to_its_mean_square`, `the_psd_of_noise_is_its_variance_per_hertz_with_any_window`,
    `the_side_lobes_of_each_window_are_as_named` (within 1 dB, from the window's transform),
    `a_and_c_weighting_match_the_table_of_the_standard` (to 0.1 dB, 31.5 Hz to 16 kHz), `the_weighting_is_applied_to_each_bin`,
    `blocks_step_by_the_overlap_and_are_timed_at_their_middle`, `the_average_is_of_the_powers_of_the_blocks`,
    `a_sweep_moves_up_in_the_spectrogram`, `a_signal_shorter_than_a_block_or_an_odd_size_is_refused`,
    `the_reduced_grid_keeps_the_greatest_value_of_each_cell`, `the_test_signal_is_repeatable_and_its_noise_has_the_rms_asked_for`,
    `the_default_signal_shows_the_small_tone_with_hanning_and_hides_it_with_no_window`,
    `log_columns_cover_every_bin_from_one_in_order_at_equal_log_widths`, `a_log_grid_keeps_the_greatest_value_of_its_bins`;
    in the app `the_log_axis_has_lines_at_one_two_and_five_of_each_decade`, `the_log_axis_draws_with_every_data_size`,
    `the_view_draws_the_spectrum_of_the_default_signal`, `every_setting_gives_a_spectrum_that_draws`,
    `the_spectrogram_is_coloured_again_for_a_new_range_or_theme`, `a_change_while_an_analysis_runs_is_analysed_after_it`,
    `the_spectrum_view_draws_and_a_run_shows_the_benchmark`,
    `frequencies_keep_three_digits_and_change_unit`, `the_heat_ramp_starts_at_the_surface_and_goes_one_way`. Looked at
    by hand in the light theme on Linux (GNOME, Wayland), from the picture of UI-26; not the dark theme, not Windows or
    macOS; the log axis looked at in the same way. Not built: *Bin reduction* and *Group name* of a channel, a signal
    from a file.

### Profile file

*   **UI-9** `[built]` The machine summary: CPU vendor, brand string, family, model and stepping
    (CPUID on x86-64; the model name or MIDR on AArch64), the instruction-set flags that matter to
    `otfft-rs` (SSE2, AVX, AVX2, FMA, the AVX-512 subsets F, DQ, BW, VL, CD and VNNI as flags even though the library does not use them yet (PLN-8, D71), NEON), the
    `Isa` that `Isa::detect()` returns, logical and physical core counts, cache sizes per level where
    the OS gives them, total memory, operating system and version, CPU architecture, and whether
    the process runs under emulation (Rosetta, x64 emulation on ARM; a profile from emulation is
    marked, not refused).
    **Built (D89):** all of the above. On x86-64 the vendor, family, model and stepping come from CPUID
    (with the extended family and model applied); on AArch64 Linux the MIDR from
    `/sys/devices/system/cpu/cpu0/regs/identification/midr_el1`, on macOS the vendor `Apple`. Physical
    cores, caches (level, kind, size, how many CPUs share one and how many there are), memory and
    the system version come from sysfs and `/proc` on Linux, `GetLogicalProcessorInformation`,
    `GlobalMemoryStatusEx` and `RtlGetVersion` on Windows, and `sysctl` on macOS. Emulation is
    `IsWow64Process2` on Windows (an x86-64 build on Arm64) and `sysctl.proc_translated` on macOS
    (Rosetta 2); the window shows a warning for it. A value the system does not give is left out,
    not guessed. The new profile keys are optional, so older profiles still read. The window shows
    the summary in the header's hover and `otfft-bench-cli info` prints it.
    Tests: `the_machine_summary_is_filled`,
    `the_machine_summary_has_the_cores_caches_memory_and_system`,
    `a_profile_without_the_newer_machine_keys_still_reads`, and in `machine/sys.rs` the parsing of
    the CPUID signature, of a Linux tree and of Windows records. Not verified: the Windows and macOS
    paths were only compiled for their targets, not run; the emulation flags were not seen set.
*   **UI-10** `[done]` *Save profile* writes one file, `otfft-profile-<cpu>-<date>.json`, UTF-8,
    with `"format": "otfft-profile"` and a `"version": 1`. It holds: the machine summary (UI-9), the
    app and `otfft-rs` versions and git commit, the compiler and target triple, the preset and every
    setting, the libraries with versions (UI-7), and every measurement: kind, length, library, `Isa`,
    class, threads, the 7 samples in ns, the median, the checked/wrong flag, the noisy flag, and
    whether the thread was pinned (the CPU) and raised (UI-5), and with the C++ library the backend its
    plans were asked for (`cpp_backend`, D126). A reader ignores unknown
    keys (so version 1 can grow); a file with another `version` is refused with the version
    named.
    **Built:** Without the FFTW and C++ versions, which do not exist yet; the git commit is that of the build. (`a_profile_round_trips_through_json`, `unknown_keys_are_ignored`, `another_version_or_format_is_refused_with_its_name` in `bench-core/tests/profile.rs`) `settings.cpp_backend` (D126) is `auto`, `avx2`, `avx512`, ... when the run had the C++ library and absent or `null` otherwise, also in files made before it (`the_profile_records_the_pinning_and_old_files_without_it_are_read`); the CSV has no settings, and each C++ row's `isa` column is the backend the plan really used.
*   **UI-11** `[built]` Privacy: the profile contains no user name, host name, IP or MAC address,
    serial number, file path or environment variable. Before it is written, the window shows exactly
    what will be in the file (the summary fields and the size) and the user chooses *Save* or
    *Cancel*; nothing is written or sent without that. The profile is never sent by the app (UI-12); the only network use is the download of UI-21.
    **Built:** The content of the file has no user or host name and no path (`the_file_has_no_user_or_host_name_and_no_path`). *Save profile...* shows what will be written (size, machine, the whole text) with *Save* and *Cancel*, and nothing is written before *Save* (`a_run_reaches_results_and_the_review_then_a_saved_file`). The command line writes only where `--out` says.
*   **UI-12** `[built]` Sending is a GitHub issue, by hand (D100, replacing the e-mail of D68). After saving,
    the app offers *Report on GitHub*: it opens the browser at a new issue in the project's repository with
    the profile form (`.github/ISSUE_TEMPLATE/profile.yml`, which labels it `profile`) and the title
    `otfft-rs profile: <CPU brand>, <os> <arch>, otfft-rs <version>`, and shows the saved file in the file
    manager, because a link cannot attach a file; the user drags it into the form and submits. The link
    carries the title and nothing else from the profile. The issue is public and needs a GitHub account;
    the form says what the file holds. The app does not upload, and has no account or token (the downloads
    of UI-21 and UI-23 are the only network use). *Show file* stays for later.
    **Built:** The file name, the title and the link (`issue_url`: the form and the encoded title only) are tested, and that the form exists with the label, the title prefix and a required field for the file (`the_file_name_has_the_cpu_and_the_date_and_no_odd_characters`, `the_title_names_cpu_system_and_version`, `the_issue_link_opens_the_profile_form_with_the_encoded_title_only`, `the_profile_form_is_in_the_repository` in `bench-core/tests/share.rs`). The window has *File > Report on GitHub* (opens the link through `rundll32`, `open` or `xdg-open`, and the file manager; not tested) and *File > Show file*. Not seen: the form on github.com before this is merged (GitHub shows forms from the default branch).
*   **UI-13** `[done]` From a profile the maintainers can rebuild a tuning table: `otfft-bench
    profile-to-tuning FILE --out TABLE` (command line, same binary) writes the fastest class per
    `Isa` and length in the format of TUN-1, with the CPU in the comments. It refuses a profile with
    wrong entries, or noisy entries that could change the fastest class at that length, and says
    which (D90).
    **Built (D90):** the table is made of the rows of otfft-rs that are complex, on one thread, with a
    class, at a power of two; for each instruction set and length the class with the smallest median
    wins (with *all instruction sets* the profile has the classes of every set, else only of the
    detected one). The comments hold the CPU brand, its identity and system and any emulation (UI-9), the versions and
    the preset, each length where another class is within 5% of the fastest, and the noisy rows that
    were more than 5% slower than the fastest. A wrong class row, a noisy one that is the fastest or
    within 5% of it, an instruction set or class this library does not know, or a profile without
    class rows (the *Quick* preset) refuses the whole profile: every reason is printed, the exit code
    is 1 and nothing is written. Without `--out` the table goes to standard output. The text is read back
    with `Tuning::parse` before it is written.
    Tests: `the_table_has_the_fastest_class_per_instruction_set_and_length`,
    `wrong_rows_and_noisy_rows_that_could_change_the_winner_are_refused_and_named`,
    `a_noisy_row_too_slow_to_win_is_kept_in_the_comments`,
    `a_profile_without_class_rows_or_with_unknown_names_is_refused` (`bench-core/tests/tuning.rs`),
    `profile_to_tuning_writes_a_table_or_refuses_and_writes_nothing` (`bench-app/src/cli.rs`).

### Packaging

*   **UI-14** `[built]` The release workflow (GitHub Actions, on a version tag, after `cargo test`
    and `cargo clippy --all-targets` pass on the three systems, BLD-6) builds, in release mode:
    *   Windows x86-64 only (ARM64 is not in version 1, D70): an installer (`.msi` or `.exe`),
        per-user install without administrator rights, a Start menu entry, an uninstaller.
    *   Linux x86-64 and AArch64: an `AppImage` and a `.tar.gz`; a `.deb` as well if cheap.
    *   macOS: one `.dmg` with a universal app (x86-64 and AArch64).
    Each artifact carries the license texts of `LICENSE` and of every dependency of the app, and is
    named `otfft-bench-<version>-<os>-<arch>`. The release also publishes SHA-256 sums.
    **Built:** `.github/workflows/release.yml` and `packaging/` (D77): Windows x86-64 as an `.msi` built with WiX 5.0.2 (D96: for the current user without administrator rights or for all users, Start menu entry, removed in *Installed apps*; it replaced the Inno Setup `.exe`) and a portable `.zip`; Linux x86-64 and AArch64 as `.AppImage` and `.tar.gz`; macOS as one `.dmg` with a universal app; `THIRD-PARTY-LICENSES.txt` from `cargo about`; `SHA256SUMS` and a pre-release on a version tag whose name matches the app version, after the tests and clippy. Names are `otfft-bench-<version>-<os>-<arch>`; the release job refuses any other file (`v0.0.1` had shipped the two `appimagetool` downloads, since deleted from it). Run on 2026-12-17 by the pull request that adds it (#74, GitHub-hosted runners): all four jobs built their packages and passed the smoke tests of UI-15, after two fix-ups (the scripts lacked the executable bit; the AppImage runtime rejects the app's options, so the test runs it with `APPIMAGE_EXTRACT_AND_RUN=1`). The Windows installer was also uninstalled and the files were gone. Not run by hand on a clean machine; nothing was tried on Intel macOS, and the GUI was not started in CI (the smoke test is the command line). **Icon (D93):** one design, the FFT butterfly on a tile (`packaging/icon.svg`; the bare mark is the logo of the library, `docs/logo.svg`). `packaging/icons/make-icons.py` renders it with Inkscape into PNGs of 16 to 1024 pixels, a Windows `.ico` and a macOS `.icns`, which are committed. Windows: `bench-app/build.rs` builds the `.ico` into both executables (`winresource`, a build dependency of the app on Windows only), and the installer shows it (`SetupIconFile`); macOS: the bundle has the `.icns` (`CFBundleIconFile`); Linux: the AppImage has the SVG. The window sets the 256-pixel PNG as its icon and `otfft-bench` as its app ID, the name of the `.desktop` file. Tests: `the_window_icon_is_a_square_rgba_image`, `the_windows_icon_has_every_size_as_a_png_inside_the_file`, `the_macos_icon_has_its_sizes_up_to_1024` (`bench-app/src/main.rs`). Not seen yet in Explorer, the macOS Dock or a Linux desktop.
    **Debian package (D94):** `packaging/linux/make-deb.sh` builds `otfft-bench-<version>-linux-<arch>.deb` (amd64, arm64) with `dpkg-deb`: the stripped app in `/usr/bin`, its `.desktop` file in `/usr/share/applications`, the icon as SVG and PNGs of 16 to 512 pixels in `/usr/share/icons/hicolor`, `LICENSE` as `/usr/share/doc/otfft-bench/copyright` and the third-party licences beside it. `Depends` has the libraries the binary links (from `dpkg-shlibdeps`, so the glibc of the build machine is the lowest it accepts) and the graphics libraries the window loads at run time (EGL, GL, xkbcommon); the Wayland and X11 libraries are `Recommends`, FFTW `Suggests`. The release workflow builds it next to the AppImage and its smoke test installs it with `apt`, checks the desktop entry and the icon, makes a profile with the installed `otfft-bench` and removes it again. Built and unpacked on Ubuntu 26.04 x86-64; not yet installed on a desktop or run in the workflow.
*   **UI-15** `[built]` The installed app runs on a clean machine: no Rust, no compiler, no FFTW,
    no C++ runtime beyond what the operating system has. Checked in CI by starting the installed app
    headless (UI-16) on a clean runner of each system and reading back a profile.
    **Built:** The workflow installs (Windows: the MSI with `msiexec /qn` for the current user, checks the Start menu entry, then removes it with `msiexec /x`) or opens (Linux: the AppImage unpacked, macOS: the mounted `.dmg`) each package on its runner and runs `otfft-bench run --preset quick`, then checks that the profile is a version 1 profile with only correct results; the AppImage must also have its icon (`.DirIcon`, which `appimagetool` makes from the 256 px PNG at the top of the AppDir). A runner has Rust installed, so "a clean machine" is not met strictly; no FFTW or C++ library is installed or needed at present. Run in CI (see UI-14).
*   **UI-16** `[built]` The same binary has a command line without a window: `otfft-bench run
    --preset quick --out FILE`, for CI, for machines without a display and for support. It prints
    progress to stderr and exits non-zero when the run fails or a result is wrong. The window needs
    no special rights; on Linux it works under X11 and Wayland.
    **Built:** On Windows (D78) the release `otfft-bench.exe` has no console window; with arguments it attaches to the console it was started from (not when its output is redirected), and `otfft-bench-cli.exe` is the same command line as a console program, which a shell waits for (`the_test_process_has_its_handles_or_attaching_is_harmless` in `bench-app/src/console.rs`; the packages check both in CI: UI-15). Checked by hand on one Windows machine: the subsystems (window, console), the window program with arguments and no console, with redirected output, and its output appearing in a `cmd` window. `otfft-bench info` and `otfft-bench run [--preset quick] [--out FILE]` (progress on stderr, exit code 1 on a wrong result, 2 on a bad argument). `fetch-cpp`, `fetch-fftw` and `profile-to-tuning` do not exist.
*   **UI-17** `[built]` Version 1 ships **unsigned** (D69): no Windows code signing, no Apple Developer ID,
    no notarisation. The release notes and the download page say so and show, per system, how to start it:
    Windows SmartScreen (*More info*, *Run anyway*), macOS Gatekeeper (right-click *Open*, or
    `xattr -d com.apple.quarantine`), Linux `chmod +x` for the AppImage. Trust comes from the SHA-256
    sums of UI-14 and from the source being buildable. Signing is added when certificates exist; no rule
    here changes then except this one.
    **Built:** `packaging/README.md` says how to start an unsigned build on each system; the release notes point to it. No signing step exists.

### C++ OTFFT artefacts

*   **UI-20** `[built]` The C++ project (<https://github.com/DEWETRON/otfft>) publishes the artefacts, read on
    2026-12-17 in the pre-release `v11.6.0-rc2` and in its `docs/spec/capi.md` (issues #111, #113, #114 closed,
    #112 open). Per release: `manifest.json` (`schema` 1; per file `name`, `install_name`, `role` of `library`,
    `runtime`, `symbols` or `license`, `os`, `arch`, `target`, `backends`, `abi_version`, `library_version`,
    `compiler`, `git_commit`, `requires`, `sha256`, `size`), `SHA256SUMS`, the licences, and a pdb apart.
    The C interface (`otfft_c.h`, ABI 1, 32 functions, CAPI-1 to CAPI-9): complex plans in place on interleaved
    `double` pairs with the six scales, real plans (`n` real in, **n** complex out, the whole spectrum, as our
    `fwd0`), a backend per plan (`AUTO` never picks AVX-512 up to `rc3`; from `rc4` it picks it first where the CPU can run it, C++ D93, D126), a thread count per plan, buffers 64-byte aligned
    (`otfft_c_alloc`), a plan not thread safe. Files in `rc2`: Windows x86-64, Linux x86-64, macOS AArch64
    (macOS 15 or newer, with its own `libomp`); **missing: Linux AArch64 and macOS x86-64** (#112), so the
    NEON comparison on Linux and on Intel Macs waits for it. Needs on the user's machine: `libgomp.so.1` on
    Linux, `VCOMP140.DLL` and the Visual C++ runtime on Windows (the app says so when the load fails).
    The Windows file was loaded and run (UI-22); the Linux and macOS files only in CI (Linux) or not yet (macOS).
*   **UI-21** `[built]` *Get C++ OTFFT* in the window downloads the manifest and the file for this system
    from the release page of the C++ repository, after the user has seen the URL, the version and the
    size and agreed. The file is chosen from `manifest.json` by `os` and `arch` and `role` (never by its
    name), the runtime and licence files of the same target come with it, all are stored under their
    `install_name`, and a release is used only if its `abi_version` is one the app knows (UI-22). Pre-releases
    are offered only when the user asks for them; until a release without `prerelease` exists, that is the
    only choice, and the window says so. Every file is checked against the SHA-256 of the manifest and refused if it differs; it
    goes in the app's own data folder, never run before the check. The request carries no data about the
    machine or the user (no identifier, no query beyond the file names). Without network, or with a file
    the user already has, *Choose file...* does the same offline. The app says which version it used, and
    the profile records it (UI-10). The command line has `otfft-bench fetch-cpp` for the same.
    **Built:** `bench-core/src/fetch.rs` (D80). The window's *Get C++ OTFFT...* opens a window that says what it will look at and asks nothing of the machine: *Look at the release page* reads the list of releases (`api.github.com/repos/DEWETRON/otfft/releases`) and the `manifest.json` of the newest release that has one (a draft or a release without a manifest is skipped; pre-releases only with the check box), then shows version, release, size, the URL of every file and the folder; *Download* fetches the files, which are checked in memory against the manifest's SHA-256 and size, written under a temporary name and renamed to the `install_name` in `<data folder>/cpp/<tag>/` (`%LOCALAPPDATA%\otfft-bench`, `~/Library/Application Support/otfft-bench`, `$XDG_DATA_HOME` or `~/.local/share/otfft-bench`). A file that is there and matches is not fetched again; one that was changed is. The library is then loaded (UI-22). The files chosen are `library`, `runtime` and `license` for this `os` and `arch` (and `all`), by field, never by name; the `.pdb` (100 MB) is left out; a file name with a path in it, a manifest of another schema, tag or ABI version is refused. `otfft-bench fetch-cpp [--prerelease] [--yes]` shows the same and asks `[y/N]` unless `--yes`. Tests: `bench-core/tests/fetch.rs` (canned answers: release choice, files per system, refusals, the requests, a stored file is a checked file, a wrong hash or size leaves nothing, a changed file is fetched again) and `the_get_window_shows_a_plan_and_an_error_and_a_download_that_fails_loads_nothing`. Run for real on 2026-12-17 on Windows x86-64 against `v11.6.0-rc3` (18 MB, verified, loaded, a quick run with it). Known: the lookup itself is the consent step (the window text says what it reads before the button); the app says the version in the window message and the profile has it; no progress bar for a file; TLS roots are those of the `webpki-roots` crate; the Linux and macOS downloads were not run.
*   **UI-22** `[built]` The C interface is called through a thin loader in the app (one `unsafe` module
    with the invariant stated and tested, AGENTS.md rule 4). A library whose interface version the app does
    not know is refused with both versions named, not called.
    **Built:** `bench-core/src/cpp.rs` (the `libloading` crate opens the file; every `unsafe` block states its invariant; plans and buffers borrow the library and are not `Send`, CAPI-7; buffers come from `otfft_c_alloc`, CAPI-6). Errors: not loadable (with the hint about `libgomp` / the Visual C++ runtime), a function missing, another `otfft_c_abi_version` (`Abi { found, known }`), a status of the library. Tests (`bench-core/tests/cpp.rs`): a missing file and a library that is not otfft (`kernel32.dll`, `libm.so.6`) are refused; against a real library, complex lengths 1 to 100 (powers of two, mixed, 17) and real lengths 2 to 100 match the direct sum, forward (`fwd0`) and inverse (`inv`, no scale, `a_complex_plan_inverts_without_scale_as_the_direct_sum`, `a_real_plan_inverts_a_spectrum_without_scale`; the real inverse destroys its input, CAPI-4), odd real and zero length give a status, and a run has the rows and the version. A backend is chosen with `Cpp::with_backend` (D126): each backend the library can run gives plans that match the direct sum and report that backend, one it cannot run is refused with `unsupported backend` (`a_named_backend_is_used_or_refused`), and a run with a named backend names it in its rows (`a_run_with_a_named_backend_names_it_in_its_rows`); the codes are those of `otfft_c.h` (`the_backend_codes_are_those_of_the_c_header`, `a_backend_name_gives_the_backend_back`), and `--cpp-backend` refuses an unknown name or a missing `--cpp-lib` (`a_cpp_backend_needs_a_known_name_and_a_library`). Run by hand on 2026-12-19 on Windows x86-64 (Core i7-1165G7, AVX-512) against two local MSVC builds of the C++ library: one with AVX-512 (C++ commit 990a1c8: `auto`, `sse2`, `avx`, `avx2` and `avx512` used, `neon` refused) and one without (`avx512` refused although the CPU has it). The fetch tests read the `v11.6.0-rc3` and `v11.6.0-rc4` manifests (`the_files_are_chosen_by_os_arch_and_role_and_the_symbols_stay_out`). The real-library tests run when `OTFFT_C_LIBRARY` names a file and otherwise say they are skipped; CI sets it on Linux and Windows from the `v11.6.0-rc2` artefact, checked against its `SHA256SUMS`. Not tested: an ABI version other than 1 (no such library exists), macOS (the file needs its own `libomp`). Run by hand on 2026-12-17 on Windows x86-64 with the `rc2` DLL: loads, version `11.6`, backend `avx2`, all rows of the quick preset correct.

*   **UI-23** `[built]` *Get FFTW* helps the user obtain `libfftw3` without us distributing it. The
    app never bundles, mirrors or re-hosts it, and the installer and our release pages never contain it.
    *   **Windows x86-64:** after the user has seen the URL, size and licence (GPL) and agreed, the app
        downloads the official 64-bit DLL archive from fftw.org into its data folder and unpacks the
        one DLL it needs. The archive's SHA-256 is pinned in the app (the site publishes none that we
        know of) and a different file is refused. The URL and the version offered by that site were not
        checked yet: to verify before building; the official build may be old (3.3.5) and has no
        AVX2-specific build, which the report says next to the numbers.
    *   **Linux and macOS**: fftw.org has no binaries. The app shows the command for
        the system's package manager (`apt install libfftw3-dev`, `dnf install fftw-devel`, `brew install
        fftw`, `vcpkg install fftw3`) with a copy button and a *Look again* button. It does not run a
        package manager and does not ask for administrator rights.
    *   *Choose file...* works on every system, offline too. The FFTW version found is in the profile (UI-10).
    *   The same pinned-hash and consent rules as UI-21 apply; the command line has `otfft-bench fetch-fftw`.
    **Built (D81):** `bench-core/src/fftw.rs`. Checked on 2026-12-17: <https://fftw.org/pub/fftw/fftw-3.3.5-dll64.zip> exists (HTTPS, 3,112,216 bytes) and is what fftw.org's Windows page offers (`libfftw3-3.dll`, `libfftw3f-3.dll`, `libfftw3l-3.dll`, programs, headers, `COPYING`); the site has no hash for it, so the pinned SHA-256 `cfd88dc0...439f` is the one of the file served that day. The page says 3.3.5 is the latest build it has for Windows (the current source release is 3.3.11); `fftw_version` of that DLL is `fftw-3.3.5-sse2-avx`, so it has no AVX2 code. *Get FFTW...* (window) and `fetch-fftw [--yes]` show the URL, size, licence and folder, download after consent, refuse a different size or hash without storing anything, and unpack only `libfftw3-3.dll` and `COPYING` (by name) into `<data folder>/fftw/3.3.5/`; a file that is already there and identical is kept, because the DLL is locked while the app has it loaded (found when *Download* was pressed with the downloaded copy already in use: `downloading_again_keeps_files_that_are_the_same_even_if_they_cannot_be_replaced`). The app looks for FFTW at start (that folder first, then `libfftw3-3.dll`, `libfftw3.so.3`, `libfftw3.3.dylib` and the Homebrew folders by the system's search); on Linux and macOS *Get FFTW...* shows `apt` / `dnf` / `brew` commands with *Copy* and *Look again* and runs nothing. Tests (`bench-core/tests/fftw.rs`): refusals; against a real FFTW (the file in `OTFFT_FFTW_LIBRARY`, else the first the system offers, else skipped) complex lengths 1 to 100 and real lengths 2 to 100 match the direct sum, a plan for length 0 is an error, and a run has the rows and the version; the download with canned archives (only the two entries unpacked, a changed or shorter archive refused, an archive without the DLL refused); a window test. Run for real on Windows x86-64: downloaded, hash matched, loaded, a quick run with all four libraries correct. CI installs `libfftw3-double3` (Linux), `fftw` (Homebrew) or runs `fetch-fftw --yes` (Windows) before the tests; those steps ran for the first time in the PR. Not decided: whether the GPL note in the window is enough (D67).

### Layout and dependencies

*   **UI-18** `[built]` The app is a separate crate in a Cargo workspace (`bench-app/`), so the
    library keeps no dependencies (AGENTS.md rule 3, BLD-2) and `cargo test` at the root stays as
    fast. The measuring code the app and `benches/four_way.rs` share lives in a small crate of its
    own that has no dependencies and is not published
    (`publish = false`, BLD-4). The app uses `egui`/`eframe` (D66) and a JSON library.
    **Built:** `bench-core/` (measuring, machine, profile, share; depends on `otfft-rs` and `rustfft`) and `bench-app/` (binary `otfft-bench`, `egui`) are members of the workspace in the root `Cargo.toml`, as is `bench-measure/`, a dependency of `bench-core` and a dev-dependency of the library for `four_way` (D85).
*   **UI-19** `[built]` Tests: the measuring code against the direct sum (a wrong transform is
    flagged, UI-3), the profile writer and reader round trip, a profile with unknown keys is read, one
    with another version is refused, a profile has none of the fields of UI-11 (checked on the
    text of a file made on the test machine), `profile-to-tuning` gives a file that `Tuning::parse`
    reads and `with_tuning` uses (TUN-1, TUN-4). The window itself is tested by hand, plus the
    headless start of UI-15.
    **Built:** The measuring check, the profile round trip, unknown keys, another version, the privacy of the file and the window's state changes are tested. `profile-to-tuning` and the headless start of UI-15 are open.
*   **UI-24** `[built]` One design for the whole window (D88). Layout: the machine in a header line (the CPU
    flags on hover), the run and the libraries to compare with in a panel on the left, the results in the
    middle, the last message (and *Repeat N noisy*) in a status bar, the file actions and settings in a menu
    bar (UI-25); in the header, after the name, *Benchmark* and *Spectrum* choose the view (UI-29). Every library has one name and one
    colour wherever it appears: charts, legends and table headers (otfft-rs blue, RustFFT and `realfft`
    orange, C++ OTFFT aqua, FFTW yellow; the first four slots of the dataviz guidance's categorical palette,
    checked for colour-blind separation on egui's light and dark surfaces). States are status icons in
    fixed colours (ok, warning, error) next to text in the text colour, never colour alone and never a
    library's colour. Times carry a unit with three significant digits (`812 ns`, `12.3 µs`), ratios
    and speed-ups are written `1.23×`, lengths from 2^10 up as `2^k`; the chart axes use the same
    formats. The libraries are rows of one form (name and version, *Use*, *Get...*, *Choose file...*, the
    message); every dialog has the same width and place, the facts as a two-column list, and its buttons
    at the bottom right, the main action first. The file dialogs run on their own thread for both
    libraries. The window follows the system's light or dark theme.
    **Built:** `bench-app/src/style.rs` holds the names, colours, formats and building blocks, and the window
    uses only those (`times_keep_three_digits_and_change_unit`, `lengths_are_powers_from_two_to_the_ten`,
    `every_library_of_a_profile_has_one_name_and_one_colour`, `a_status_colour_is_never_a_library_colour`,
    `the_style_applies_to_both_themes`, `the_window_draws_in_the_light_and_the_dark_theme`,
    `a_finished_run_says_how_it_went_in_the_status_bar`, `a_library_that_is_loaded_can_be_left_out_of_the_run`).
    Looked at by hand on Linux (GNOME, Wayland) only. A library is chosen with the file dialog or *Get...*, for both libraries alike; a typed path is not offered (rejected in D88), and `--cpp-lib` / `--fftw-lib` take one on the command line. Missing: texture for print or forced colours.

*   **UI-25** `[built]` A minimal menu bar above the header (D103). *File*: *Open profile...* (a saved
    profile in place of the results, UI-8), *Save profile...* (UI-11), *Export CSV...* (UI-6), *Report on
    GitHub* and *Show file* (UI-12), *Quit* (cancels a run first). *Settings*: *Pin to one CPU and raise
    priority* (D76; the run panel says when it is off) and the theme: *System*, *Light* or *Dark*, kept for the
    next start in `settings.txt` in the app's data folder (D104). Ctrl+O and Ctrl+S (Cmd on macOS) do what
    *Open profile...* and *Save profile...* do, when those can; the menu shows the keys. Nothing
    else: the run and the libraries to compare with stay in the left panel. The file actions are not in the
    status bar any more. An opened profile shows its rows, charts and conditions as they were saved, says
    which file and machine it came from, warns when that is not this machine, and can be saved again,
    exported or reported; *Repeat N noisy* is not offered for it, and a new run replaces it. A file that is
    not a profile leaves what is shown and says why. Opening uses the file dialog on its own thread, like the
    libraries'.
    **Built:** `bench-app/src/app.rs` (`menu`, `open_profile`, `opened_note`). Tests: `a_saved_profile_opens_and_says_where_it_came_from`, `the_window_draws_with_each_theme_preference`, `ctrl_s_saves_and_ctrl_o_waits_for_the_run`, and in `bench-app/src/settings.rs` `the_theme_is_read_from_its_line_and_anything_else_is_ignored`, `setting_the_theme_keeps_the_other_lines_and_has_one_theme_line`, `a_theme_saved_to_a_file_is_loaded_again`. Not tested: clicking the menus and the file dialog (the window was opened on Linux, GNOME on Wayland; the clicks were not reported).

*   **UI-26** `[built]` The window can draw its own picture for the documentation (D105). With
    `OTFFT_BENCH_SCREENSHOT=<file.png>` it opens the profile named by `OTFFT_BENCH_OPEN` (UI-25), or with
    `OTFFT_BENCH_VIEW=spectrum` shows the *Spectrum* view (UI-29), draws ten
    frames, writes what it shows as a PNG through eframe's screenshot command (`ViewportCommand::Screenshot`)
    and closes; in the theme it would use. Nothing is uploaded. `docs/bench-app.png` in the README is made so.
    The status bar and the note name the profile by its file name only, not its folder.
    **Built:** `bench-app/src/shot.rs`. Test: `an_image_is_written_as_a_png_of_its_size_and_pixels`. The whole path (window, screenshot, PNG) was run on Linux (GNOME, Wayland) for the README picture; not on Windows or macOS.

Decided
-------

*   D66: `egui`/`eframe` as the GUI toolkit.
*   D67: FFTW is never shipped; it is loaded at run time and, on Windows, downloaded by the user's app from fftw.org (UI-23).
*   D68: profiles are sent by e-mail with a prefilled subject (UI-12). Superseded by D100.
*   D69: version 1 is shipped unsigned (UI-17).
*   D70: version 1 targets Windows x86-64, Linux x86-64 and AArch64, macOS universal; Windows ARM64 is left out.
*   D71: AVX-512 is planned for the library, later; the app records the CPU flags now and times a new `Isa` when it exists.
*   D72: the C++ OTFFT comes from the artefacts of the C++ release, downloaded and loaded at run time (UI-7, UI-20 to UI-22).
*   D73: the benchmark app is a workspace of `bench-core` and `bench-app` beside the library (UI-18).
*   D74: the window is `egui` 0.38 with `egui_plot` 0.39, drawn by `App::show`, which tests call without a window system (UI-1, UI-19).
*   D75: a profile row with `class: None` is what `new` gives; `class: Some` is one explicit class (UI-4).
*   D76: the measuring thread pins itself and raises its priority by default; the noisy rule drops the smallest and the largest sample (UI-5).
*   D77: installers: Inno Setup (superseded by D96), AppImage plus tar.gz, universal dmg, one workflow, `cargo about` for the licence texts (UI-14).
*   D78: on Windows a release `otfft-bench.exe` is a window program with no console; `otfft-bench-cli.exe` is the console program (UI-16).
*   D80: the C++ OTFFT is downloaded by the app from the release page, checked against the manifest's SHA-256, in two steps (UI-21).
*   D82: the Profile preset: every available instruction set, default-class rows, and thread rows measured unpinned (UI-2, UI-4).
*   D81: FFTW is loaded at run time, found on the system or downloaded (Windows x86-64) with a pinned SHA-256, and timed like the others (UI-7, UI-23).
*   D79: the C++ OTFFT is loaded with `libloading` through its C interface (ABI 1) and timed like the others, one thread, `fwd0` (UI-7, UI-22).
*   D156: the system score is the geometric mean of otfft-rs MFLOPS over the powers of two, complex and real, one thread (UI-27).
*   D157: a run ends with a popup of the score; *Loop* repeats the run until *Stop* and then shows all scores (UI-28).
*   D158: a *Spectrum* view: the averaged spectrum and the spectrogram of a test signal for the settings of an FFT channel (UI-29).
*   D159: a log frequency axis for the *Spectrum* view, and one frequency axis for both diagrams (UI-29).
*   D152: the Windows power mode is reported only under the Balanced plan (UI-5).
*   D83: progress and time left go by an estimated cost per length (UI-1).
*   D84: a custom run is a list of jobs and a `Scope`, as the presets are; RustFFT stays the reference when it is not timed (UI-2).
*   D85: the measuring method is a crate without dependencies, shared by the app and `four_way` (UI-3, UI-18).
*   D86: thread rows for classes, instruction sets, C++ OTFFT and FFTW (UI-4).
*   D87: the bar chart shows times relative to otfft-rs (UI-6).
*   D88: one design for the window: layout, library names and colours, status icons, formats (UI-24).
*   D89: the machine summary is read from the system without new dependencies (UI-9).
*   D90: a tuning table from a profile takes the smallest median; noisy rows refuse it only where they could change the winner (UI-13).
*   D91: the power and core conditions of a run are recorded and warned about, not changed (UI-5).
*   D92: noisy rows are repeated by measuring their lengths again and replacing only them (UI-5).
*   D93: one icon, the FFT butterfly, rendered into each system's format and committed (UI-14).
*   D94: a `.deb` built with `dpkg-deb` alone, with the window's run-time libraries named by hand (UI-14).
*   D95: the CSV export starts with the columns of `four_way` and adds the app's after them (UI-6).
*   D96: the Windows installer is an MSI built with WiX 5.0.2, for the current user or all users (UI-14).
*   D97: throttling is seen as a fall of the pinned CPU's clock and as a limit the system reports (UI-5).
*   D98: the real FFT runs its complex transform of half the length on threads (UI-4).
*   D99: the time a run is done at, in local time, from the system without a date library (UI-1).
*   D100: profiles are sent as a GitHub issue with an issue form, not by e-mail (UI-12).
*   D101: FFTW's real transform is timed on threads like its complex one (UI-4).
*   D102: the C++ OTFFT's real transform is timed on threads like its complex one (UI-4).
*   D103: a minimal menu bar for files and settings; a saved profile can be opened again (UI-25).
*   D104: the theme is kept in a settings file of the app's own, not with eframe's persistence (UI-25).
*   D105: the README picture is drawn by the app itself, from a saved profile (UI-26).
*   Still to record as `Dn` once made: the profile format (UI-10).

Questions
---------

*   None open.
