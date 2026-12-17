//! Running a preset (UI-2): first step, the *Quick* preset (complex forward transforms of otfft-rs
//! through `ComplexFft::new` and of RustFFT, powers of two).

use crate::machine::MachineInfo;
use crate::measure::{self, Samples};
use crate::profile::{Library, Measurement, Profile, Settings};
use otfft_rs::{Complex, ComplexFft, Direction, Scale};
use rustfft::{FftPlanner, num_complex::Complex64};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Quick,
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Quick => "quick",
        }
    }
    pub fn from_name(s: &str) -> Option<Preset> {
        (s == "quick").then_some(Preset::Quick)
    }
    /// 2^4 to 2^20 in steps of two (UI-2).
    pub fn lengths(self) -> Vec<usize> {
        (4..=20).step_by(2).map(|k| 1usize << k).collect()
    }
}

/// What the run is doing, for a progress display (UI-1).
#[derive(Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub library: &'static str,
    pub length: usize,
}

fn measurement(library: &str, n: usize, isa: Option<String>, samples: Option<Samples>) -> Measurement {
    Measurement {
        kind: "complex".to_string(),
        length: n,
        library: library.to_string(),
        isa,
        class: None,
        threads: 1,
        median_ns: samples.as_ref().map(|s| s.median()),
        noisy: samples.as_ref().is_some_and(|s| s.is_noisy()),
        correct: samples.is_some(),
        samples_ns: samples.map(|s| s.ns).unwrap_or_default(),
    }
}

/// Times otfft-rs and RustFFT for one length. The otfft-rs result is checked against RustFFT first
/// and not timed when it is wrong (UI-3).
pub fn complex_forward(n: usize, sample_seconds: f64) -> Vec<Measurement> {
    let r = measure::random(2 * n);
    let src: Vec<Complex> = r.as_chunks::<2>().0.iter().map(|p| Complex::new(p[0], p[1])).collect();
    let src64: Vec<Complex64> = src.iter().map(|c| Complex64::new(c.re, c.im)).collect();
    let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
    let mut want = src64.clone();
    plan.process(&mut want);

    let fft = ComplexFft::new(n).expect("length 1 or more");
    let isa = otfft_rs::isa_name(fft.isa()).to_string();
    let mut x = src.clone();
    let mut w = vec![Complex::default(); fft.scratch_len()];
    fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths");
    let err = measure::rel_error(x.iter().map(|c| (c.re, c.im)), want.iter().map(|c| (c.re, c.im)));
    let ours = if measure::is_correct(err) {
        Some(measure::measure_with(
            |refill| {
                if refill {
                    x.copy_from_slice(&src)
                } else {
                    fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths")
                }
            },
            sample_seconds,
        ))
    } else {
        None
    };

    let mut sc = vec![Complex64::new(0.0, 0.0); plan.get_inplace_scratch_len()];
    let mut z = src64.clone();
    let theirs = measure::measure_with(
        |refill| {
            if refill {
                z.copy_from_slice(&src64)
            } else {
                plan.process_with_scratch(&mut z, &mut sc)
            }
        },
        sample_seconds,
    );
    vec![measurement("otfft-rs", n, Some(isa), ours), measurement("rustfft", n, None, Some(theirs))]
}

/// Runs the preset over `lengths`. `cancel` is looked at between measurements; the results so far are
/// returned. `progress` is called before each length.
pub fn run(
    preset: Preset,
    lengths: &[usize],
    sample_seconds: f64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Profile {
    let mut measurements = Vec::new();
    for (i, &n) in lengths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress(Progress { done: i, total: lengths.len(), library: "otfft-rs, rustfft", length: n });
        measurements.extend(complex_forward(n, sample_seconds));
    }
    Profile::new(
        MachineInfo::detect(),
        Settings { preset: preset.name().to_string(), kinds: vec!["complex".to_string()], lengths: lengths.to_vec() },
        vec![
            Library { name: "otfft-rs".to_string(), version: "0.0.1".to_string() },
            Library { name: "rustfft".to_string(), version: "6.4.1".to_string() },
        ],
        measurements,
    )
}
