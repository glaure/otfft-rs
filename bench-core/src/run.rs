//! Running a preset (UI-2): a list of jobs, one per kind and length. Each job times otfft-rs
//! (`ComplexFft::new` or `RealFft::new`, what a caller gets, `class: None`), optionally every class on
//! the instruction set that `Isa::detect()` returns (`class: Some`, UI-4), and RustFFT or `realfft`.
//! Every otfft-rs result is checked against RustFFT / `realfft` first and not timed when it is wrong (UI-3).

use crate::cpp::Cpp;
use crate::fftw::Fftw;
use crate::machine::MachineInfo;
use crate::measure::{self, Samples};
use crate::profile::{Library, Measurement, Profile, Settings};
use crate::sched;
use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, RealFft, Scale};
use realfft::RealFftPlanner;
use rustfft::{FftPlanner, num_complex::Complex64};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The optional comparison libraries of a run (UI-7).
#[derive(Clone, Copy, Default)]
pub struct Libs<'a> {
    pub cpp: Option<&'a Cpp>,
    pub fftw: Option<&'a Fftw>,
}

/// The name of FFTW in a profile.
pub const FFTW: &str = "fftw";

/// The name of the C++ library in a profile.
pub const CPP: &str = "otfft-cpp";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Complex,
    Real,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Complex => "complex",
            Kind::Real => "real",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub kind: Kind,
    pub length: usize,
}

/// Complex jobs for these lengths.
pub fn complex_jobs(lengths: &[usize]) -> Vec<Job> {
    lengths.iter().map(|&length| Job { kind: Kind::Complex, length }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Quick,
    Standard,
}

/// Smooth lengths (factors 2, 3, 5, 7: mixed radix), as `benches/other_lengths.rs`.
const SMOOTH: [usize; 9] = [12, 60, 360, 1000, 5040, 10_080, 59_049, 100_000, 1_000_000];
/// Lengths with a large prime factor (Bluestein).
const PRIMES: [usize; 6] = [11, 13, 101, 1009, 10_007, 100_003];
/// Even lengths that are not powers of two, for the real transform.
const REAL_OTHER: [usize; 7] = [24, 120, 1000, 10_080, 100_000, 20_014, 200_006];

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Quick => "quick",
            Preset::Standard => "standard",
        }
    }
    pub fn from_name(s: &str) -> Option<Preset> {
        match s {
            "quick" => Some(Preset::Quick),
            "standard" => Some(Preset::Standard),
            _ => None,
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Preset::Quick => "Quick: complex, powers of two 2^4 to 2^20 in steps of two",
            Preset::Standard => "Standard: complex and real, 2^4 to 2^22, smooth lengths and primes, every class",
        }
    }
    /// Whether every class of the detected instruction set is timed too (UI-4).
    pub fn classes(self) -> bool {
        self == Preset::Standard
    }
    /// The jobs of the preset (UI-2).
    pub fn jobs(self) -> Vec<Job> {
        match self {
            Preset::Quick => complex_jobs(&(4..=20).step_by(2).map(|k| 1usize << k).collect::<Vec<_>>()),
            Preset::Standard => {
                let pow2: Vec<usize> = (4..=22).map(|k| 1usize << k).collect();
                let mut jobs = complex_jobs(&pow2);
                jobs.extend(complex_jobs(&SMOOTH));
                jobs.extend(complex_jobs(&PRIMES));
                jobs.extend(pow2.iter().map(|&length| Job { kind: Kind::Real, length }));
                jobs.extend(REAL_OTHER.iter().map(|&length| Job { kind: Kind::Real, length }));
                jobs
            }
        }
    }
}

/// What the run is doing, for a progress display (UI-1).
#[derive(Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub kind: &'static str,
    pub length: usize,
}

fn measurement(
    kind: Kind,
    library: &str,
    n: usize,
    isa: Option<String>,
    class: Option<String>,
    samples: Option<Samples>,
) -> Measurement {
    Measurement {
        kind: kind.name().to_string(),
        length: n,
        library: library.to_string(),
        isa,
        class,
        threads: 1,
        median_ns: samples.as_ref().map(|s| s.median()),
        noisy: samples.as_ref().is_some_and(|s| s.is_noisy()),
        correct: samples.is_some(),
        samples_ns: samples.map(|s| s.ns).unwrap_or_default(),
    }
}

/// The classes that can be timed on `isa` at the power of two `n`.
fn class_plans(n: usize, isa: Isa) -> Vec<(Kernel, ComplexFft)> {
    if !n.is_power_of_two() {
        return Vec::new();
    }
    Kernel::ALL.iter().filter_map(|&k| ComplexFft::with_kernel_isa(n, k, isa).ok().map(|f| (k, f))).collect()
}

fn complex_job(n: usize, classes: bool, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    let r = measure::random(2 * n);
    let src: Vec<Complex> = r.as_chunks::<2>().0.iter().map(|p| Complex::new(p[0], p[1])).collect();
    let src64: Vec<Complex64> = src.iter().map(|c| Complex64::new(c.re, c.im)).collect();
    let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
    let mut want = src64.clone();
    plan.process(&mut want);

    let time_ours = |fft: &ComplexFft, class: Option<String>| {
        let isa = Some(otfft_rs::isa_name(fft.isa()).to_string());
        let mut x = src.clone();
        let mut w = vec![Complex::default(); fft.scratch_len()];
        fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths");
        let err = measure::rel_error(x.iter().map(|c| (c.re, c.im)), want.iter().map(|c| (c.re, c.im)));
        let samples = measure::is_correct(err).then(|| {
            measure::measure_with(
                |refill| {
                    if refill {
                        x.copy_from_slice(&src)
                    } else {
                        fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths")
                    }
                },
                sample_seconds,
            )
        });
        measurement(Kind::Complex, "otfft-rs", n, isa, class, samples)
    };

    let mut out = Vec::new();
    out.push(time_ours(&ComplexFft::new(n).expect("length 1 or more"), None));
    if classes {
        for (k, fft) in class_plans(n, Isa::detect()) {
            out.push(time_ours(&fft, Some(otfft_rs::kernel_name(k))));
        }
    }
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
    out.push(measurement(Kind::Complex, "rustfft", n, None, None, Some(theirs)));
    if let Some(cpp) = libs.cpp {
        out.extend(cpp_complex(cpp, n, &src, &want, sample_seconds));
    }
    if let Some(fftw) = libs.fftw {
        out.extend(fftw_complex(fftw, n, &r, &want, sample_seconds));
    }
    out
}

/// FFTW, complex, out of place (it keeps its input), `FFTW_MEASURE`, one thread, no scale (UI-7).
fn fftw_complex(fftw: &Fftw, n: usize, src: &[f64], want: &[Complex64], sample_seconds: f64) -> Option<Measurement> {
    let mut plan = fftw.complex_plan(n).ok()?;
    plan.copy_input(src);
    plan.execute();
    let err = measure::rel_error(
        plan.output().as_chunks::<2>().0.iter().map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples =
        measure::is_correct(err).then(|| measure::measure_with(|refill| if !refill { plan.execute() }, sample_seconds));
    Some(measurement(Kind::Complex, FFTW, n, None, None, samples))
}

/// FFTW, real to complex: `n` doubles in, `n / 2 + 1` bins out.
fn fftw_real(fftw: &Fftw, n: usize, x: &[f64], want: &[Complex64], sample_seconds: f64) -> Option<Measurement> {
    let mut plan = fftw.real_plan(n).ok()?;
    plan.copy_input(x);
    plan.execute();
    let err = measure::rel_error(
        plan.output().as_chunks::<2>().0.iter().map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples =
        measure::is_correct(err).then(|| measure::measure_with(|refill| if !refill { plan.execute() }, sample_seconds));
    Some(measurement(Kind::Real, FFTW, n, None, None, samples))
}

/// C++ OTFFT, complex, in place, no scale, one thread (UI-7). `None` when the library has no plan for `n`.
fn cpp_complex(cpp: &Cpp, n: usize, src: &[Complex], want: &[Complex64], sample_seconds: f64) -> Option<Measurement> {
    let plan = cpp.complex_plan(n).ok()?;
    let mut buf = cpp.buffer(2 * n).ok()?;
    let fill = |b: &mut [f64]| {
        for (d, c) in b.as_chunks_mut::<2>().0.iter_mut().zip(src) {
            d[0] = c.re;
            d[1] = c.im;
        }
    };
    fill(buf.as_mut_slice());
    plan.fwd0(&mut buf).ok()?;
    let err = measure::rel_error(
        buf.as_slice().as_chunks::<2>().0.iter().map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples = measure::is_correct(err).then(|| {
        measure::measure_with(
            |refill| {
                if refill {
                    fill(buf.as_mut_slice())
                } else {
                    plan.fwd0(&mut buf).expect("plan and buffer match")
                }
            },
            sample_seconds,
        )
    });
    Some(measurement(Kind::Complex, CPP, n, Some(plan.isa().to_string()), None, samples))
}

/// C++ OTFFT, real: `n` doubles in, all `n` bins out, as `fwd0` of otfft-rs.
fn cpp_real(cpp: &Cpp, n: usize, x: &[f64], want: &[Complex64], sample_seconds: f64) -> Option<Measurement> {
    let plan = cpp.real_plan(n).ok()?;
    let mut input = cpp.buffer(n).ok()?;
    let mut out = cpp.buffer(2 * n).ok()?;
    input.as_mut_slice().copy_from_slice(x);
    plan.fwd0(&input, &mut out).ok()?;
    let err = measure::rel_error(
        out.as_slice().as_chunks::<2>().0.iter().take(n / 2 + 1).map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples = measure::is_correct(err).then(|| {
        measure::measure_with(|refill| if !refill { plan.fwd0(&input, &mut out).expect("plan and buffers match") }, sample_seconds)
    });
    Some(measurement(Kind::Real, CPP, n, Some(plan.isa().to_string()), None, samples))
}

fn real_job(n: usize, classes: bool, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    let x = measure::random(n);
    let rplan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut sc = rplan.make_scratch_vec();
    let mut spectrum = rplan.make_output_vec();
    let mut input = x.clone();
    rplan.process_with_scratch(&mut input, &mut spectrum, &mut sc).expect("buffer lengths");
    let want = spectrum.clone();

    let time_ours = |fft: &RealFft, class: Option<String>| {
        let isa = Some(otfft_rs::isa_name(fft.isa()).to_string());
        let mut y = vec![Complex::default(); n];
        fft.fwd0(&x, &mut y);
        // otfft-rs writes all N bins; the reference has N / 2 + 1 (the rest is the mirror)
        let err = measure::rel_error(y.iter().take(n / 2 + 1).map(|c| (c.re, c.im)), want.iter().map(|c| (c.re, c.im)));
        let samples = measure::is_correct(err)
            .then(|| measure::measure_with(|refill| if !refill { fft.fwd0(&x, &mut y) }, sample_seconds));
        measurement(Kind::Real, "otfft-rs", n, isa, class, samples)
    };

    let mut out = Vec::new();
    out.push(time_ours(&RealFft::new(n).expect("even length"), None));
    if classes && n.is_power_of_two() {
        for &k in Kernel::ALL {
            if let Ok(fft) = RealFft::with_kernel_isa(n, k, Isa::detect()) {
                out.push(time_ours(&fft, Some(otfft_rs::kernel_name(k))));
            }
        }
    }
    let theirs = measure::measure_with(
        |refill| {
            if refill {
                input.copy_from_slice(&x)
            } else {
                rplan.process_with_scratch(&mut input, &mut spectrum, &mut sc).expect("buffer lengths")
            }
        },
        sample_seconds,
    );
    out.push(measurement(Kind::Real, "realfft", n, None, None, Some(theirs)));
    if let Some(cpp) = libs.cpp {
        out.extend(cpp_real(cpp, n, &x, &want, sample_seconds));
    }
    if let Some(fftw) = libs.fftw {
        out.extend(fftw_real(fftw, n, &x, &want, sample_seconds));
    }
    out
}

/// Times one job.
pub fn measure_job(job: Job, classes: bool, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    match job.kind {
        Kind::Complex => complex_job(job.length, classes, sample_seconds, libs),
        Kind::Real => real_job(job.length, classes, sample_seconds, libs),
    }
}

/// How a run is made.
#[derive(Clone, Debug)]
pub struct Options {
    /// The shortest sample, in seconds.
    pub sample_seconds: f64,
    /// Pin the calling thread to its CPU and raise its priority for the run (D76).
    pub pin_and_raise: bool,
    /// The C++ OTFFT library to compare with, if the user chose one (UI-7).
    pub cpp: Option<Arc<Cpp>>,
    /// The FFTW to compare with, if one was found or chosen (UI-7, UI-23).
    pub fftw: Option<Arc<Fftw>>,
}

impl Default for Options {
    fn default() -> Self {
        Options { sample_seconds: measure::SAMPLE_SECONDS, pin_and_raise: true, cpp: None, fftw: None }
    }
}

/// Runs `jobs`. `cancel` is looked at between jobs; the results so far are returned. `progress` is
/// called before each job. With `options.pin_and_raise` the calling thread is pinned and raised for
/// the length of the call, and put back after.
pub fn run(
    preset: Preset,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Profile {
    let sample_seconds = options.sample_seconds;
    let (guard, conditions) = if options.pin_and_raise {
        let (g, c) = sched::pin_and_raise();
        (Some(g), c)
    } else {
        (None, sched::Conditions::default())
    };
    let libs = Libs { cpp: options.cpp.as_deref(), fftw: options.fftw.as_deref() };
    let mut measurements = Vec::new();
    for (i, &job) in jobs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress(Progress { done: i, total: jobs.len(), kind: job.kind.name(), length: job.length });
        measurements.extend(measure_job(job, preset.classes(), sample_seconds, &libs));
    }
    drop(guard);
    let mut kinds: Vec<String> = Vec::new();
    let mut lengths: Vec<usize> = Vec::new();
    for j in jobs {
        if !kinds.iter().any(|k| k == j.kind.name()) {
            kinds.push(j.kind.name().to_string());
        }
        if !lengths.contains(&j.length) {
            lengths.push(j.length);
        }
    }
    lengths.sort_unstable();
    let mut libraries = vec![
        Library { name: "otfft-rs".to_string(), version: "0.0.1".to_string() },
        Library { name: "rustfft".to_string(), version: "6.4.1".to_string() },
    ];
    if kinds.iter().any(|k| k == "real") {
        libraries.push(Library { name: "realfft".to_string(), version: "3.5.1".to_string() });
    }
    if let Some(cpp) = &options.cpp {
        libraries.push(Library { name: CPP.to_string(), version: cpp.version().to_string() });
    }
    if let Some(fftw) = &options.fftw {
        libraries.push(Library { name: FFTW.to_string(), version: fftw.version().to_string() });
    }
    Profile::new(
        MachineInfo::detect(),
        Settings {
            preset: preset.name().to_string(),
            kinds,
            lengths,
            pin_and_raise: options.pin_and_raise,
            pinned_cpu: conditions.pinned_cpu,
            priority_raised: conditions.priority_raised,
        },
        libraries,
        measurements,
    )
}
