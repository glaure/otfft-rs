Tuning
======

`Tuning`: a table of the fastest algorithm class (`Kernel`) per instruction set and power-of-two
length, read from a text file; `ComplexFft::with_tuning` uses it; the tool `ffttune` measures it and
writes the file. After the C++ tuning file (its D22, D23, FAC-9 to FAC-13) for the serial table;
without the global store (D47).

Rules
-----

*   **TUN-1** `[done]` A tuning file is text: the first line that is not blank or a comment is
    `otfft-tuning 1`; every later one is `<isa> <log2 N> <class>` with `<isa>` one of `scalar`, `sse2`,
    `neon`, `avx2`, `avx2fma`, `avx512` (D153), `<log2 N>` from 0 to 40 and `<class>` one of `Dif4`, `Dif8`, `Dif16`,
    `Dit4`, `Dit8`, `Dit16`. `#` starts a comment, on its own line or behind an entry; blank lines
    are ignored. `Tuning::parse` and `Tuning::load` read it.
    (`a_table_is_read_with_comments_and_blank_lines`)
*   **TUN-2** `[done]` A file is refused with `TuningError { line, message }`, the 1-based line of the
    fault, when: the header is missing or is not version 1 (`otfft-tuning 2`); an entry has other than
    three fields; the instruction set or class is unknown (names are case-sensitive); `log2 N` is not a
    number from 0 to 40; an instruction set and length appear twice. An empty file, or a file that
    cannot be read, gives line 0. (`a_bad_table_is_refused_with_its_line`)
*   **TUN-3** `[done]` `Tuning::kernel(isa, n)` returns the class of the entry for the instruction set
    and `log2 N = log2 n`, and `None` for a length without an entry, another instruction set or a
    length that is not a power of two. `Tuning::set` replaces an entry; `Tuning::to_text` writes the
    table, sorted by instruction set and length, behind comment lines, in the format of TUN-1, and
    `parse` gives the same table back. (`text_and_table_round_trip`)
*   **TUN-4** `[done]` `ComplexFft::with_tuning(n, &tuning)` plans a power of two with the class that
    the table has for `n` on `Isa::detect()`; with `Avx512`, where it has no `avx512` entry, with the class of its
    `avx2` entry on `Avx512` (D155, as C++ D93: `with_tuning_on_avx512_falls_back_to_the_avx2_entry`); where it has none, with the class of its `avx2fma` entry
    for `n` and `Isa::Avx2Fma` if the CPU has AVX2 and FMA (D130: the opt-in to the fused multiply-add
    that D24 promised; `detect()` never chooses it); else with `Kernel::default_for_isa` on
    `Isa::detect()`. Any other length is planned as `ComplexFft::new` does, and 0 is refused. The result
    is the DFT as for any class.
    (`with_tuning_uses_the_class_of_the_table_and_the_default_elsewhere`,
    `with_tuning_uses_an_avx2fma_entry_where_the_cpu_has_fma`)
*   **TUN-5** `[done]` `ffttune` (`cargo run --release --bin ffttune -- [--isa NAME] [--min-log N]
    [--max-log N] [--repeats R] [--batch-ms MS] [--out FILE]`; defaults: `Isa::detect()`, 1, 22, 9, 20)
    plans every class for each power-of-two length, drops a class whose forward transform differs from
    that of `Dif4` by more than `1e-9 * N` in a bin (shown as `-`), times one forward and one inverse
    transform (both scaled by `1/sqrt N`) as the median of `R` batches of about `MS` milliseconds,
    prints the table in microseconds with the fastest class and a mark when a runner-up is within 5%,
    and with `--out` writes the fastest class per length as a file of TUN-1 (comments: the CPU model
    from `/proc/cpuinfo` or `unknown`, the settings, the lengths with a tie), then reads the file back
    and fails if the library gives another table. Arguments out of range, an unknown option or
    instruction set, or one that this CPU lacks, exit with an error before anything is measured.
    (`ffttune_writes_a_table_that_the_library_reads`, `ffttune_refuses_bad_arguments`)
*   **TUN-6** `[gap]` The built-in rule `Kernel::default_for_isa` does not read a table: a file is used
    only where the caller passes it to `with_tuning`. There is no threaded table, no table for the
    real FFT, DCT, mixed radix or Bluestein, and a file is not checked against the CPU that loads it
    (D47). The table of the Ryzen 3900X is in B30.
