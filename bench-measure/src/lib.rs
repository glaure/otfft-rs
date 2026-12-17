//! The measuring method of `benches/four_way.rs` and of the benchmark app (UI-3, D85), which is that
//! of the C++ benchmark of the fork: the input is refilled every `REFILL` runs, 7 samples of at least
//! 2 ms each. Both use this crate; a change here changes what the numbers in `docs/benchmarks.md` mean.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Runs between two refills of the input (a transform in place destroys its input).
pub const REFILL: usize = 64;
/// Samples taken per measurement.
pub const SAMPLES: usize = 7;
/// Shortest sample, in seconds.
pub const SAMPLE_SECONDS: f64 = 0.002;
/// A measurement whose samples differ by more than this fraction of the median is noisy (UI-5), after
/// the smallest and the largest sample are left out (D76): one outlier does not make a run noisy.
pub const NOISY_SPREAD: f64 = 0.10;

/// The samples of one measurement, in ns per run, sorted.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub ns: Vec<f64>,
}

impl Samples {
    pub fn median(&self) -> f64 {
        self.ns[self.ns.len() / 2]
    }
    /// `(max - min) / median`.
    pub fn spread(&self) -> f64 {
        (self.ns[self.ns.len() - 1] - self.ns[0]) / self.median().max(1e-300)
    }
    /// `(max - min) / median` of the samples without the smallest and the largest.
    pub fn trimmed_spread(&self) -> f64 {
        let t = &self.ns[1..self.ns.len() - 1];
        (t[t.len() - 1] - t[0]) / self.median().max(1e-300)
    }
    pub fn is_noisy(&self) -> bool {
        self.trimmed_spread() > NOISY_SPREAD
    }
}

/// Times `f`: `f(true)` refills the input, `f(false)` runs one transform.
pub fn measure<F: FnMut(bool)>(f: F) -> Samples {
    measure_with(f, SAMPLE_SECONDS)
}

/// As `measure` with another shortest sample (tests use a short one).
pub fn measure_with<F: FnMut(bool)>(f: F, sample_seconds: f64) -> Samples {
    measure_cancellable(f, sample_seconds, &AtomicBool::new(false)).expect("nobody cancels")
}

/// As `measure_with`, until `cancel` is set: it is looked at during the calibration and before every
/// sample (UI-1). `None` when it was set; there are no samples then.
pub fn measure_cancellable<F: FnMut(bool)>(f: F, sample_seconds: f64, cancel: &AtomicBool) -> Option<Samples> {
    measure_samples(f, sample_seconds, SAMPLES, cancel)
}

/// As `measure_cancellable` with another number of samples, 3 or more (a custom run, UI-2).
pub fn measure_samples<F: FnMut(bool)>(mut f: F, sample_seconds: f64, samples: usize, cancel: &AtomicBool) -> Option<Samples> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    if cancelled() {
        return None;
    }
    f(true);
    f(false);
    f(false);
    let t0 = Instant::now();
    let mut k = 0usize;
    while t0.elapsed().as_secs_f64() < sample_seconds || k < 1 {
        if cancelled() {
            return None;
        }
        f(false);
        k += 1;
        if k.is_multiple_of(REFILL) {
            f(true);
        }
    }
    let per = t0.elapsed().as_secs_f64() / k as f64;
    let reps = ((sample_seconds / per).ceil() as usize).max(1);
    let mut ns: Vec<f64> = (0..samples)
        .map(|_| {
            if cancelled() {
                return None;
            }
            f(true);
            let s = Instant::now();
            for i in 0..reps {
                f(false);
                if (i + 1).is_multiple_of(REFILL) {
                    f(true);
                }
            }
            Some(s.elapsed().as_secs_f64() * 1e9 / reps as f64)
        })
        .collect::<Option<_>>()?;
    ns.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(Samples { ns })
}

/// Relative error of `got` against `want` (both interleaved re, im pairs).
pub fn rel_error(got: impl Iterator<Item = (f64, f64)>, want: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for ((ar, ai), (br, bi)) in got.zip(want) {
        num += (ar - br).powi(2) + (ai - bi).powi(2);
        den += br * br + bi * bi;
    }
    (num / den.max(1e-300)).sqrt()
}

/// Whether a relative error is acceptable (UI-3: `1e-9`).
pub fn is_correct(rel_error: f64) -> bool {
    rel_error.is_finite() && rel_error < 1e-9
}

/// Random numbers in [-1, 1] (xorshift; the same as `four_way`, for every library and every run).
pub fn random(n: usize) -> Vec<f64> {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_stops_before_the_next_sample() {
        let cancel = AtomicBool::new(false);
        let mut samples_begun = 0;
        let mut calibrated = false;
        let t0 = Instant::now();
        let r = measure_cancellable(
            |refill| {
                // the first refill is the warm-up, the next one (after the calibration) opens sample 1
                if refill && calibrated {
                    samples_begun += 1;
                    cancel.store(true, Ordering::Relaxed);
                }
                calibrated |= !refill && t0.elapsed().as_secs_f64() > 0.02;
                if !refill {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            },
            0.02,
            &cancel,
        );
        assert!(r.is_none());
        assert_eq!(samples_begun, 1);
    }

    /// The input data is part of the method: other numbers would make old and new results differ.
    #[test]
    fn the_input_is_the_same_in_every_version() {
        assert_eq!(random(3), [0.719588241561633, -0.21139732328732652, -0.03882425190101646]);
    }

    #[test]
    fn a_set_flag_runs_nothing() {
        let r = measure_cancellable(|_| panic!("must not run"), 0.001, &AtomicBool::new(true));
        assert!(r.is_none());
    }
}
