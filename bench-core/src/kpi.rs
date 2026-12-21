//! The system score (UI-27, D156): one number for how fast otfft-rs is on this system, made from a run.
//!
//! It is the geometric mean of the speed, in MFLOPS, of `ComplexFft::new` and `RealFft::new` on one thread and
//! the instruction set that `Isa::detect()` gave, over the powers of two from 2^4 to 2^22, using only rows that are
//! right. MFLOPS is the usual FFT convention, `5 N log2 N / time` for the complex transform and
//! half of that for the real one (FFTW's benchmark uses the same), so the number says how fast a transform is
//! for its size and does not grow just because a length is long. The geometric mean makes a gain of 10% at any
//! length count the same. Two scores compare when their runs covered the same lengths; the score says what it
//! covered. A noisy row stays in (its median of 7 samples is the robust value, and dropping it would change which
//! lengths a score covers from run to run); the score says how many there were.

use crate::profile::{Measurement, Profile};

/// The shortest and the longest length that count: the powers of two 2^4 to 2^22 of the Standard preset.
pub const MIN_LOG2: u32 = 4;
pub const MAX_LOG2: u32 = 22;
/// Lengths per kind in a complete run.
pub const LENGTHS: usize = (MAX_LOG2 - MIN_LOG2 + 1) as usize;
/// A kind needs at least this many lengths to have a score of its own.
pub const MIN_LENGTHS: usize = 3;

/// The score of one kind (complex or real).
#[derive(Clone, Debug, PartialEq)]
pub struct KindScore {
    /// Geometric mean of the MFLOPS of the lengths used.
    pub mflops: f64,
    /// How many of the [`LENGTHS`] powers of two went into it.
    pub lengths: usize,
}

/// The score of a run and what it is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    /// The score: the geometric mean of the kinds that have one, in MFLOPS.
    pub value: f64,
    pub complex: Option<KindScore>,
    pub real: Option<KindScore>,
    /// How many of the rows in the score are noisy: the more, the more the score may differ from run to run.
    pub noisy_used: usize,
}

impl Score {
    /// Both kinds, every power of two: scores of complete runs compare with each other.
    pub fn is_complete(&self) -> bool {
        [&self.complex, &self.real].iter().all(|k| k.as_ref().is_some_and(|k| k.lengths == LENGTHS))
    }
}

/// The speed of one transform in MFLOPS: `5 N log2 N / time` complex, `2.5 N log2 N / time` real, with the time in ns.
pub fn mflops(kind: &str, n: usize, median_ns: f64) -> f64 {
    let flops = if kind == "real" { 2.5 } else { 5.0 } * n as f64 * (n as f64).log2();
    flops / median_ns * 1e3
}

fn geometric_mean(values: &[f64]) -> f64 {
    (values.iter().map(|v| v.ln()).sum::<f64>() / values.len() as f64).exp()
}

/// Whether a row is of the kind the score is made from, before the noise is looked at.
fn counts(p: &Profile, m: &Measurement) -> bool {
    m.library == "otfft-rs"
        && m.class.is_none()
        && m.threads == 1
        && m.isa.as_deref() == Some(p.machine.detected_isa.as_str())
        && m.length.is_power_of_two()
        && (MIN_LOG2..=MAX_LOG2).contains(&m.length.trailing_zeros())
}

fn kind_score(p: &Profile, kind: &str, noisy_used: &mut usize) -> Option<KindScore> {
    let mut by_length: Vec<(usize, f64)> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.kind == kind && counts(p, m)) {
        if !m.correct || by_length.iter().any(|(n, _)| *n == m.length) {
            continue;
        }
        let Some(t) = m.median_ns.filter(|t| *t > 0.0) else { continue };
        if m.noisy {
            *noisy_used += 1;
        }
        by_length.push((m.length, mflops(kind, m.length, t)));
    }
    if by_length.len() < MIN_LENGTHS {
        return None;
    }
    let values: Vec<f64> = by_length.iter().map(|(_, v)| *v).collect();
    Some(KindScore { mflops: geometric_mean(&values), lengths: values.len() })
}

/// The score of a profile, or `None` when it has fewer than [`MIN_LENGTHS`] right powers of two for both kinds.
pub fn score(p: &Profile) -> Option<Score> {
    let mut noisy_used = 0;
    let complex = kind_score(p, "complex", &mut noisy_used);
    let real = kind_score(p, "real", &mut noisy_used);
    let kinds: Vec<f64> = [&complex, &real].iter().filter_map(|k| k.as_ref().map(|k| k.mflops)).collect();
    if kinds.is_empty() {
        return None;
    }
    Some(Score { value: geometric_mean(&kinds), complex, real, noisy_used })
}

/// The number with thousands separated by a thin space: `31 245`.
pub fn format_value(v: f64) -> String {
    let digits = format!("{:.0}", v.round());
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

impl Score {
    /// One line: the score and its parts, what it covers, and what was left out.
    pub fn summary(&self) -> String {
        let part = |name: &str, k: &Option<KindScore>| {
            k.as_ref().map(|k| format!("{name} {} ({} of {LENGTHS} lengths)", format_value(k.mflops), k.lengths))
        };
        let parts: Vec<String> = [part("complex", &self.complex), part("real", &self.real)].into_iter().flatten().collect();
        let mut s = format!("{} MFLOPS: {}", format_value(self.value), parts.join(", "));
        if !self.is_complete() {
            s.push_str("; partial, it compares only with a score of a run over the same lengths");
        }
        if self.noisy_used > 0 {
            s.push_str(&format!("; {} of its rows are noisy, so it can vary from run to run", self.noisy_used));
        }
        s
    }
}
