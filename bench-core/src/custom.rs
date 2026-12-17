//! The custom run (UI-2): what the user filled in, and the jobs and the scope it stands for.

use crate::run::{Job, Kind, Scope};
use otfft_rs::ComplexFft;

/// The longest length the form accepts: the buffers of a job at 2^26 already take several GB.
pub const MAX_LENGTH: usize = 1 << 26;

/// The form, as the user fills it in. [`Custom::plan`] checks it.
#[derive(Clone, Debug)]
pub struct Custom {
    pub complex: bool,
    pub real: bool,
    /// For example `16, 1000, 2^10..2^20`.
    pub lengths: String,
    pub classes: bool,
    pub all_isas: bool,
    /// Time RustFFT and `realfft`. They check the results whether they are timed or not.
    pub rustfft: bool,
    /// Thread counts, for example `2, 4`; empty for none.
    pub threads: String,
    /// Samples per measurement: odd, so that the median is one of them.
    pub samples: usize,
}

impl Default for Custom {
    fn default() -> Self {
        Custom {
            complex: true,
            real: false,
            lengths: "2^8..2^16".to_string(),
            classes: false,
            all_isas: false,
            rustfft: true,
            threads: String::new(),
            samples: crate::measure::SAMPLES,
        }
    }
}

fn items(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ';']).map(str::trim).filter(|s| !s.is_empty())
}

fn exponent(s: &str) -> Option<u32> {
    s.trim().strip_prefix("2^")?.parse().ok()
}

/// Lengths from text: numbers, `2^k`, and `2^a..2^b` for every power of two from the first to the last.
/// Sorted, each once.
pub fn parse_lengths(text: &str) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    let max = MAX_LENGTH.ilog2();
    for item in items(text) {
        if let Some((a, b)) = item.split_once("..") {
            match (exponent(a), exponent(b)) {
                (Some(a), Some(b)) if a <= b && b <= max => out.extend((a..=b).map(|k| 1usize << k)),
                _ => return Err(format!("{item}: a range is written 2^a..2^b, with a <= b <= {max}")),
            }
        } else {
            let n = match exponent(item) {
                Some(k) => 1usize.checked_shl(k).filter(|_| k <= max),
                None => item.parse().ok(),
            };
            match n {
                Some(n) if (1..=MAX_LENGTH).contains(&n) => out.push(n),
                _ => return Err(format!("{item}: not a length from 1 to 2^{max}")),
            }
        }
    }
    if out.is_empty() {
        return Err("enter at least one length".to_string());
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

fn parse_threads(text: &str) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for item in items(text) {
        match item.parse::<usize>() {
            // one thread is always measured
            Ok(1) => {}
            Ok(t) if (2..=1024).contains(&t) => out.push(t),
            _ => return Err(format!("{item}: not a thread count from 1 to 1024")),
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

impl Custom {
    /// The jobs and the scope of the run, or what to tell the user. The real transform gets the even
    /// lengths only.
    pub fn plan(&self) -> Result<(Vec<Job>, Scope), String> {
        if !self.complex && !self.real {
            return Err("choose complex, real or both".to_string());
        }
        let lengths = parse_lengths(&self.lengths)?;
        let threads = parse_threads(&self.threads)?;
        if self.samples < 3 || self.samples.is_multiple_of(2) {
            return Err("samples: an odd number, 3 or more".to_string());
        }
        let mut jobs = Vec::new();
        for (on, kind) in [(self.complex, Kind::Complex), (self.real, Kind::Real)] {
            let fits = |n: &usize| kind == Kind::Complex || n.is_multiple_of(2);
            if on {
                jobs.extend(lengths.iter().copied().filter(fits).map(|length| Job { kind, length }));
            }
        }
        if jobs.is_empty() {
            return Err("the real transform needs an even length".to_string());
        }
        let threaded = |j: &Job| {
            j.kind == Kind::Complex && j.length.is_power_of_two() && j.length >= ComplexFft::THREADS_MIN_LEN
        };
        if !threads.is_empty() && !jobs.iter().any(threaded) {
            return Err(format!(
                "threads are timed for complex powers of two from {} (2^{}): add such a length, or clear the threads",
                ComplexFft::THREADS_MIN_LEN,
                ComplexFft::THREADS_MIN_LEN.ilog2()
            ));
        }
        let scope = Scope {
            classes: self.classes,
            all_isas: self.all_isas,
            threads,
            reference: self.rustfft,
            samples: self.samples,
        };
        Ok((jobs, scope))
    }
}
