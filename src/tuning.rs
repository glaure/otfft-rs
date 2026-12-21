//! The tuning table (README step 8, D47): which algorithm class is the fastest for a power-of-two
//! length on an instruction set. `ffttune` measures it and writes it as a text file; the library
//! reads the file into a `Tuning`, and `ComplexFft::with_tuning` uses it.
//!
//! The format follows the tuning file of the C++ library (its D22, D23), for the serial table:
//!
//! ```text
//! otfft-tuning 1
//! # a comment, also after an entry
//! avx2 17 Dif8
//! ```
//!
//! An entry is `<isa> <log2 N> <class>`: `scalar`, `sse2`, `neon`, `avx2`, `avx2fma` or `avx512`, and a
//! class name of `Kernel` (`Dif4` to `Dit16`).

use crate::{Isa, Kernel};
use std::fmt;
use std::path::Path;

/// A tuning table: the class for some pairs of instruction set and `log2 N`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tuning {
    entries: Vec<(Isa, u32, Kernel)>,
}

/// Why a tuning file was refused: the line (1-based; 0 when the file could not be read) and the
/// reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TuningError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for TuningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 { write!(f, "{}", self.message) } else { write!(f, "line {}: {}", self.line, self.message) }
    }
}

impl std::error::Error for TuningError {}

/// The name of an instruction set in a tuning file.
pub fn isa_name(isa: Isa) -> &'static str {
    match isa {
        Isa::Scalar => "scalar",
        Isa::Sse2 => "sse2",
        Isa::Neon => "neon",
        Isa::Avx2 => "avx2",
        Isa::Avx2Fma => "avx2fma",
        Isa::Avx512 => "avx512",
    }
}

/// The instruction set of a name of `isa_name`.
pub fn isa_from_name(name: &str) -> Option<Isa> {
    Isa::ALL.iter().copied().find(|&i| isa_name(i) == name)
}

/// The name of a class in a tuning file (that of the variant: `Dif4`).
pub fn kernel_name(kernel: Kernel) -> String {
    format!("{kernel:?}")
}

fn kernel_from_name(name: &str) -> Option<Kernel> {
    Kernel::ALL.iter().copied().find(|&k| kernel_name(k) == name)
}

impl Tuning {
    /// The largest `log2 N` a file may name.
    pub const MAX_LOG: u32 = 40;

    /// An empty table: every length gets the default class.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the class for `isa` and length `2^log2n`, replacing an earlier entry.
    pub fn set(&mut self, isa: Isa, log2n: u32, kernel: Kernel) {
        match self.entries.iter_mut().find(|e| e.0 == isa && e.1 == log2n) {
            Some(e) => e.2 = kernel,
            None => {
                self.entries.push((isa, log2n, kernel));
                self.sort();
            }
        }
    }

    /// Entries by instruction set and length, so that equal tables compare equal and print the same.
    fn sort(&mut self) {
        self.entries.sort_by_key(|e| (Isa::ALL.iter().position(|&i| i == e.0), e.1));
    }

    /// The class for `isa` and the length `n`, if `n` is a power of two and the table has an entry.
    pub fn kernel(&self, isa: Isa, n: usize) -> Option<Kernel> {
        if !n.is_power_of_two() {
            return None;
        }
        let log2n = n.trailing_zeros();
        self.entries.iter().find(|e| e.0 == isa && e.1 == log2n).map(|e| e.2)
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The text of the table, entries by instruction set and length, after `comment` lines
    /// (each is written behind `# `).
    pub fn to_text(&self, comments: &[String]) -> String {
        let mut out = String::from("otfft-tuning 1\n");
        for c in comments {
            out.push_str(&format!("# {c}\n"));
        }
        for &(isa, log2n, kernel) in &self.entries {
            out.push_str(&format!("{} {} {}\n", isa_name(isa), log2n, kernel_name(kernel)));
        }
        out
    }

    /// Reads a table from text. The first line that is not blank or a comment must be
    /// `otfft-tuning 1`; every later one is an entry. An entry twice, an unknown name, a `log2 N`
    /// above `MAX_LOG`, or another number of fields is an error that names the line.
    pub fn parse(text: &str) -> Result<Self, TuningError> {
        let err = |line: usize, message: String| TuningError { line, message };
        let mut tuning = Tuning::new();
        let mut header = false;
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let content = raw.split('#').next().unwrap_or("").trim();
            if content.is_empty() {
                continue;
            }
            let fields: Vec<&str> = content.split_whitespace().collect();
            if !header {
                if fields != ["otfft-tuning", "1"] {
                    return Err(err(line, format!("expected the header `otfft-tuning 1`, found `{content}`")));
                }
                header = true;
                continue;
            }
            let [isa, log2n, kernel] = fields[..] else {
                return Err(err(line, format!("expected `<isa> <log2 N> <class>`, found `{content}`")));
            };
            let isa = isa_from_name(isa).ok_or_else(|| err(line, format!("unknown instruction set `{isa}`")))?;
            let log2n: u32 = log2n
                .parse()
                .ok()
                .filter(|&l| l <= Self::MAX_LOG)
                .ok_or_else(|| err(line, format!("`{log2n}` is not a log2 N from 0 to {}", Self::MAX_LOG)))?;
            let kernel = kernel_from_name(kernel).ok_or_else(|| err(line, format!("unknown class `{kernel}`")))?;
            if tuning.entries.iter().any(|e| e.0 == isa && e.1 == log2n) {
                return Err(err(line, format!("`{} {log2n}` appears twice", isa_name(isa))));
            }
            tuning.entries.push((isa, log2n, kernel));
        }
        if !header {
            return Err(err(0, "the file is empty: no `otfft-tuning 1` header".to_string()));
        }
        tuning.sort();
        Ok(tuning)
    }

    /// Reads a table from a file (line 0 in the error for a file that cannot be read).
    pub fn load(path: impl AsRef<Path>) -> Result<Self, TuningError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|e| TuningError { line: 0, message: format!("cannot read {}: {e}", path.display()) })?;
        Self::parse(&text)
    }
}
