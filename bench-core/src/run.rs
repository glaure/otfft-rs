//! Running a preset (UI-2): a list of jobs, one per kind and length. Each job times otfft-rs
//! (`ComplexFft::new` or `RealFft::new`, what a caller gets, `class: None`), optionally every class on
//! the instruction set that `Isa::detect()` returns (`class: Some`, UI-4), and RustFFT or `realfft`.
//! Every otfft-rs result is checked against RustFFT / `realfft` first and not timed when it is wrong (UI-3).

use crate::cpp::Cpp;
use crate::fftw::Fftw;
use crate::machine::MachineInfo;
use crate::measure::{self, Samples};
use crate::profile::{Library, Measurement, Profile, Settings};
use crate::power;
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

/// How long a sample is and when to give up (UI-1).
#[derive(Clone, Copy)]
struct Meter<'a> {
    sample_seconds: f64,
    samples: usize,
    cancel: &'a AtomicBool,
}

impl Meter<'_> {
    /// `None` when the run was cancelled.
    fn time(&self, f: impl FnMut(bool)) -> Option<Samples> {
        measure::measure_samples(f, self.sample_seconds, self.samples, self.cancel)
    }
}

static NEVER: AtomicBool = AtomicBool::new(false);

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
    /// The kind of a name of [`Kind::name`].
    pub fn from_name(s: &str) -> Option<Kind> {
        [Kind::Complex, Kind::Real].into_iter().find(|k| k.name() == s)
    }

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
    /// Standard on every instruction set the CPU can run, and with several threads for the long lengths (UI-2, UI-4).
    Profile,
    /// The jobs and the scope come from the form of the window (`custom::Custom`).
    Custom,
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
            Preset::Profile => "profile",
            Preset::Custom => "custom",
        }
    }
    pub fn from_name(s: &str) -> Option<Preset> {
        match s {
            "quick" => Some(Preset::Quick),
            "standard" => Some(Preset::Standard),
            "profile" => Some(Preset::Profile),
            _ => None,
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Preset::Quick => "Quick: complex, powers of two 2^4 to 2^20 in steps of two",
            Preset::Standard => "Standard: complex and real, 2^4 to 2^22, smooth lengths and primes, every class",
            Preset::Profile => "Profile: Standard on every instruction set of this CPU, and threads; for the file you send us",
            Preset::Custom => "Custom: choose what to measure",
        }
    }
    /// Whether every class of the detected instruction set is timed too (UI-4).
    pub fn classes(self) -> bool {
        matches!(self, Preset::Standard | Preset::Profile)
    }
    /// What the preset covers beyond the lengths: the classes, the instruction sets, the thread counts.
    /// `logical_cpus` is the number of logical CPUs of the machine.
    pub fn scope(self, logical_cpus: usize) -> Scope {
        Scope {
            classes: self.classes(),
            all_isas: self == Preset::Profile,
            threads: if self == Preset::Profile { thread_counts(logical_cpus) } else { Vec::new() },
            ..Scope::default()
        }
    }
    /// The jobs of the preset (UI-2).
    pub fn jobs(self) -> Vec<Job> {
        match self {
            Preset::Custom => Vec::new(),
            Preset::Quick => complex_jobs(&(4..=20).step_by(2).map(|k| 1usize << k).collect::<Vec<_>>()),
            Preset::Standard | Preset::Profile => {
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

/// What a run covers besides the lengths (UI-4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    /// Every class on the instruction set(s), at powers of two.
    pub classes: bool,
    /// Every instruction set that `Isa::is_available` allows, not only `Isa::detect()`.
    pub all_isas: bool,
    /// Thread counts (2 or more) for the plans where `has_thread_rows` holds; empty for none.
    pub threads: Vec<usize>,
    /// Time RustFFT and `realfft` too; they check the results either way.
    pub reference: bool,
    /// Samples per measurement.
    pub samples: usize,
}

impl Default for Scope {
    fn default() -> Self {
        Scope { classes: false, all_isas: false, threads: Vec::new(), reference: true, samples: measure::SAMPLES }
    }
}

impl Scope {
    /// The instruction sets to time: the detected one first, then (with `all_isas`) the others.
    fn isas(&self) -> Vec<Isa> {
        let detected = Isa::detect();
        let mut v = vec![detected];
        if self.all_isas {
            v.extend(Isa::ALL.iter().copied().filter(|&i| i != detected && i.is_available()));
        }
        v
    }
}

/// 2, 4, 8 ... below `cpus`, and `cpus` itself; none on a machine with one CPU.
pub fn thread_counts(cpus: usize) -> Vec<usize> {
    let mut v: Vec<usize> = std::iter::successors(Some(2usize), |t| t.checked_mul(2)).take_while(|&t| t < cpus).collect();
    if cpus >= 2 {
        v.push(cpus);
    }
    v
}

/// What the run is doing, for a progress display (UI-1).
#[derive(Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub kind: &'static str,
    pub length: usize,
    /// The estimated share of the run's work that is done, 0 to 1 (see [`job_weight`]).
    pub fraction: f64,
}

/// What a run tells while it goes (UI-1).
pub enum Event<'a> {
    /// A job begins.
    Started(Progress),
    /// A job ended (or was cancelled part way): the measurements it finished.
    Measured(&'a [Measurement]),
}

/// A rough relative cost of a job, for progress and the time left. A measurement takes its samples or,
/// at the long lengths, about a dozen transforms of `n log2 n`; only the ratios between jobs matter.
pub fn job_weight(job: Job, scope: &Scope) -> f64 {
    let n = job.length as f64;
    let one = 0.0025 * scope.samples as f64 + 12.0 * 2e-9 * n * n.max(2.0).log2();
    let pow2 = job.length.is_power_of_two();
    let isas = scope.isas().len();
    let mut rows = 1 + usize::from(scope.reference) + if job.kind == Kind::Complex { isas - 1 } else { 0 };
    if scope.classes && pow2 {
        rows += Kernel::ALL.len() * isas;
    }
    if has_thread_rows(job) {
        // otfft-rs: `new`, the classes and (complex) the other sets; C++ and FFTW are not known here
        let sets = if job.kind == Kind::Complex { isas } else { 1 };
        rows += scope.threads.len() * (sets + if scope.classes { Kernel::ALL.len() } else { 0 });
    }
    rows as f64 * one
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

/// Times one plan of otfft-rs, after checking it against `want` (UI-3).
fn time_complex(fft: &ComplexFft, class: Option<String>, src: &[Complex], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let n = src.len();
    let isa = Some(otfft_rs::isa_name(fft.isa()).to_string());
    let mut x = src.to_vec();
    let mut w = vec![Complex::default(); fft.scratch_len()];
    fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths");
    let err = measure::rel_error(x.iter().map(|c| (c.re, c.im)), want.iter().map(|c| (c.re, c.im)));
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| {
            if refill {
                x.copy_from_slice(src)
            } else {
                fft.process(&mut x, &mut w, Direction::Forward, Scale::None).expect("buffer lengths")
            }
        })?)
    } else {
        None
    };
    let mut m = measurement(Kind::Complex, "otfft-rs", n, isa, class, samples);
    m.threads = fft.threads();
    Some(m)
}

/// Whether a job gets rows on several threads (UI-4): a power of two whose complex transform is long enough
/// for `ComplexFft::with_threads` to make a two-phase plan, `ComplexFft::THREADS_MIN_LEN` for the complex
/// transform and twice that for the real one (its complex transform has half the length, D98).
pub fn has_thread_rows(job: Job) -> bool {
    let half = match job.kind {
        Kind::Complex => job.length,
        Kind::Real => job.length / 2,
    };
    job.length.is_power_of_two() && half >= ComplexFft::THREADS_MIN_LEN
}

/// The rows of the real transform on several threads at the power of two `n` from
/// `2 * ComplexFft::THREADS_MIN_LEN` (UI-4, D98), for each count in `scope.threads`:
/// `RealFft::new(n).with_threads(t)`, with `scope.classes` every class on the detected instruction set, and
/// the C++ OTFFT (D102) and FFTW of `libs`, FFTW where it has its threads library (D101). The caller must not
/// have pinned itself.
pub fn real_thread_rows(n: usize, scope: &Scope, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    let mut out = Vec::new();
    let meter = Meter { sample_seconds, samples: scope.samples, cancel: &NEVER };
    timed_thread_rows(Job { kind: Kind::Real, length: n }, scope, meter, libs, &mut out);
    out
}

/// The rows on several threads at the power of two `n` from `ComplexFft::THREADS_MIN_LEN` (UI-4), for each
/// count in `scope.threads`: `ComplexFft::new(n).with_threads(t)`, with `scope.classes` every class on the
/// detected instruction set, with `scope.all_isas` the default class on the other sets, and the C++ OTFFT and
/// FFTW of `libs` where they are given. The threads run on their own CPUs, so the caller must not have pinned
/// itself; a count for which a library makes no plan gives no row.
pub fn thread_rows(n: usize, scope: &Scope, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    let mut out = Vec::new();
    let meter = Meter { sample_seconds, samples: scope.samples, cancel: &NEVER };
    timed_thread_rows(Job { kind: Kind::Complex, length: n }, scope, meter, libs, &mut out);
    out
}

/// `None` when the run was cancelled, with the finished rows in `out`.
fn timed_thread_rows(job: Job, scope: &Scope, meter: Meter, libs: &Libs, out: &mut Vec<Measurement>) -> Option<()> {
    if scope.threads.is_empty() || !has_thread_rows(job) {
        return Some(());
    }
    let n = job.length;
    if job.kind == Kind::Real {
        return real_threads(n, scope, meter, libs, out);
    }
    let r = measure::random(2 * n);
    let src: Vec<Complex> = r.as_chunks::<2>().0.iter().map(|p| Complex::new(p[0], p[1])).collect();
    let mut want: Vec<Complex64> = src.iter().map(|c| Complex64::new(c.re, c.im)).collect();
    FftPlanner::<f64>::new().plan_fft_forward(n).process(&mut want);

    let detected = Isa::detect();
    let others: Vec<Isa> = scope.isas().into_iter().filter(|&i| i != detected).collect();
    for &t in &scope.threads {
        let mut plans: Vec<(Option<String>, ComplexFft)> = Vec::new();
        plans.extend(ComplexFft::new(n).ok().map(|f| (None, f)));
        if scope.classes {
            plans.extend(class_plans(n, detected).into_iter().map(|(k, f)| (Some(otfft_rs::kernel_name(k)), f)));
        }
        plans.extend(others.iter().filter_map(|&isa| ComplexFft::with_isa(n, isa).ok().map(|f| (None, f))));
        for (class, fft) in plans {
            let fft = fft.with_threads(t);
            if fft.threads() == t {
                out.push(time_complex(&fft, class, &src, &want, meter)?);
            }
        }
        if let Some(cpp) = libs.cpp {
            out.extend(cpp_complex(cpp, n, t, &src, &want, meter));
        }
        if let Some(fftw) = libs.fftw.filter(|f| f.has_threads()) {
            out.extend(fftw_complex(fftw, n, t, &r, &want, meter));
        }
        if meter.cancel.load(Ordering::Relaxed) {
            return None;
        }
    }
    Some(())
}

/// The real transform on threads: `new`, with classes each class on the detected instruction set, C++ and FFTW.
fn real_threads(n: usize, scope: &Scope, meter: Meter, libs: &Libs, out: &mut Vec<Measurement>) -> Option<()> {
    let x = measure::random(n);
    let rplan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut input = x.clone();
    let mut want = rplan.make_output_vec();
    rplan.process(&mut input, &mut want).expect("buffer lengths");
    for &t in &scope.threads {
        let mut plans: Vec<(Option<String>, RealFft)> = vec![(None, RealFft::new(n).expect("even length"))];
        if scope.classes {
            let isa = Isa::detect();
            plans.extend(Kernel::ALL.iter().filter_map(|&k| {
                RealFft::with_kernel_isa(n, k, isa).ok().map(|f| (Some(otfft_rs::kernel_name(k)), f))
            }));
        }
        for (class, fft) in plans {
            let fft = fft.with_threads(t);
            if fft.threads() == t {
                out.push(Measurement { threads: t, ..time_real(&fft, class, &x, &want, meter)? });
            }
        }
        if let Some(cpp) = libs.cpp {
            out.extend(cpp_real(cpp, n, t, &x, &want, meter));
        }
        if let Some(fftw) = libs.fftw.filter(|f| f.has_threads()) {
            out.extend(fftw_real(fftw, n, t, &x, &want, meter));
        }
        if meter.cancel.load(Ordering::Relaxed) {
            return None;
        }
    }
    Some(())
}

/// `fwd0` of otfft-rs, checked against `want` (`n / 2 + 1` bins) and timed.
fn time_real(fft: &RealFft, class: Option<String>, x: &[f64], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let n = x.len();
    let isa = Some(otfft_rs::isa_name(fft.isa()).to_string());
    let mut y = vec![Complex::default(); n];
    fft.fwd0(x, &mut y);
    // otfft-rs writes all N bins; the reference has N / 2 + 1 (the rest is the mirror)
    let err = measure::rel_error(y.iter().take(n / 2 + 1).map(|c| (c.re, c.im)), want.iter().map(|c| (c.re, c.im)));
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| if !refill { fft.fwd0(x, &mut y) })?)
    } else {
        None
    };
    Some(measurement(Kind::Real, "otfft-rs", n, isa, class, samples))
}

/// Adds the rows of one length to `out`; `None` when the run was cancelled, with the finished rows in `out`.
fn complex_job(n: usize, scope: &Scope, meter: Meter, libs: &Libs, out: &mut Vec<Measurement>) -> Option<()> {
    let r = measure::random(2 * n);
    let src: Vec<Complex> = r.as_chunks::<2>().0.iter().map(|p| Complex::new(p[0], p[1])).collect();
    let src64: Vec<Complex64> = src.iter().map(|c| Complex64::new(c.re, c.im)).collect();
    let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
    let mut want = src64.clone();
    plan.process(&mut want);

    let time_ours = |fft: &ComplexFft, class: Option<String>| time_complex(fft, class, &src, &want, meter);

    out.push(time_ours(&ComplexFft::new(n).expect("length 1 or more"), None)?);
    for isa in scope.isas() {
        if isa != Isa::detect()
            && let Ok(fft) = ComplexFft::with_isa(n, isa) {
                out.push(time_ours(&fft, None)?);
            }
        if scope.classes {
            for (k, fft) in class_plans(n, isa) {
                out.push(time_ours(&fft, Some(otfft_rs::kernel_name(k)))?);
            }
        }
    }
    let mut sc = vec![Complex64::new(0.0, 0.0); plan.get_inplace_scratch_len()];
    let mut z = src64.clone();
    if scope.reference {
        let theirs = meter.time(|refill| {
            if refill {
                z.copy_from_slice(&src64)
            } else {
                plan.process_with_scratch(&mut z, &mut sc)
            }
        })?;
        out.push(measurement(Kind::Complex, "rustfft", n, None, None, Some(theirs)));
    }
    if let Some(cpp) = libs.cpp {
        out.extend(cpp_complex(cpp, n, 1, &src, &want, meter));
    }
    if let Some(fftw) = libs.fftw {
        out.extend(fftw_complex(fftw, n, 1, &r, &want, meter));
    }
    (!meter.cancel.load(Ordering::Relaxed)).then_some(())
}

/// FFTW, complex, out of place (it keeps its input), `FFTW_MEASURE`, no scale (UI-7).
fn fftw_complex(fftw: &Fftw, n: usize, threads: usize, src: &[f64], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let mut plan = fftw.complex_plan_threads(n, threads).ok()?;
    plan.copy_input(src);
    plan.execute();
    let err = measure::rel_error(
        plan.output().as_chunks::<2>().0.iter().map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| if !refill { plan.execute() })?)
    } else {
        None
    };
    Some(Measurement { threads, ..measurement(Kind::Complex, FFTW, n, None, None, samples) })
}

/// FFTW, real to complex: `n` doubles in, `n / 2 + 1` bins out, on `threads` threads (D101).
fn fftw_real(fftw: &Fftw, n: usize, threads: usize, x: &[f64], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let mut plan = fftw.real_plan_threads(n, threads).ok()?;
    plan.copy_input(x);
    plan.execute();
    let err = measure::rel_error(
        plan.output().as_chunks::<2>().0.iter().map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| if !refill { plan.execute() })?)
    } else {
        None
    };
    Some(Measurement { threads, ..measurement(Kind::Real, FFTW, n, None, None, samples) })
}

/// C++ OTFFT, complex, in place, no scale (UI-7). `None` when the library has no plan for `n`.
fn cpp_complex(cpp: &Cpp, n: usize, threads: usize, src: &[Complex], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let plan = cpp.complex_plan_threads(n, threads).ok()?;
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
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| {
            if refill {
                fill(buf.as_mut_slice())
            } else {
                plan.fwd0(&mut buf).expect("plan and buffer match")
            }
        })?)
    } else {
        None
    };
    Some(Measurement { threads, ..measurement(Kind::Complex, CPP, n, Some(plan.isa().to_string()), None, samples) })
}

/// C++ OTFFT, real: `n` doubles in, all `n` bins out, as `fwd0` of otfft-rs, on `threads` threads (D102).
fn cpp_real(cpp: &Cpp, n: usize, threads: usize, x: &[f64], want: &[Complex64], meter: Meter) -> Option<Measurement> {
    let plan = cpp.real_plan_threads(n, threads).ok()?;
    let mut input = cpp.buffer(n).ok()?;
    let mut out = cpp.buffer(2 * n).ok()?;
    input.as_mut_slice().copy_from_slice(x);
    plan.fwd0(&input, &mut out).ok()?;
    let err = measure::rel_error(
        out.as_slice().as_chunks::<2>().0.iter().take(n / 2 + 1).map(|p| (p[0], p[1])),
        want.iter().map(|c| (c.re, c.im)),
    );
    let samples = if measure::is_correct(err) {
        Some(meter.time(|refill| if !refill { plan.fwd0(&input, &mut out).expect("plan and buffers match") })?)
    } else {
        None
    };
    Some(Measurement { threads, ..measurement(Kind::Real, CPP, n, Some(plan.isa().to_string()), None, samples) })
}

fn real_job(n: usize, scope: &Scope, meter: Meter, libs: &Libs, out: &mut Vec<Measurement>) -> Option<()> {
    let x = measure::random(n);
    let rplan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut sc = rplan.make_scratch_vec();
    let mut spectrum = rplan.make_output_vec();
    let mut input = x.clone();
    rplan.process_with_scratch(&mut input, &mut spectrum, &mut sc).expect("buffer lengths");
    let want = spectrum.clone();

    let time_ours = |fft: &RealFft, class: Option<String>| time_real(fft, class, &x, &want, meter);

    out.push(time_ours(&RealFft::new(n).expect("even length"), None)?);
    if scope.classes && n.is_power_of_two() {
        for isa in scope.isas() {
            for &k in Kernel::ALL {
                if let Ok(fft) = RealFft::with_kernel_isa(n, k, isa) {
                    out.push(time_ours(&fft, Some(otfft_rs::kernel_name(k)))?);
                }
            }
        }
    }
    if scope.reference {
        let theirs = meter.time(|refill| {
            if refill {
                input.copy_from_slice(&x)
            } else {
                rplan.process_with_scratch(&mut input, &mut spectrum, &mut sc).expect("buffer lengths")
            }
        })?;
        out.push(measurement(Kind::Real, "realfft", n, None, None, Some(theirs)));
    }
    if let Some(cpp) = libs.cpp {
        out.extend(cpp_real(cpp, n, 1, &x, &want, meter));
    }
    if let Some(fftw) = libs.fftw {
        out.extend(fftw_real(fftw, n, 1, &x, &want, meter));
    }
    (!meter.cancel.load(Ordering::Relaxed)).then_some(())
}

/// Times one job.
pub fn measure_job(job: Job, classes: bool, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    measure_scoped(job, &Scope { classes, ..Scope::default() }, sample_seconds, libs)
}

/// Times one job with a scope (instruction sets, classes). The thread rows are made by [`thread_rows`].
pub fn measure_scoped(job: Job, scope: &Scope, sample_seconds: f64, libs: &Libs) -> Vec<Measurement> {
    let mut out = Vec::new();
    timed_job(job, scope, Meter { sample_seconds, samples: scope.samples, cancel: &NEVER }, libs, &mut out);
    out
}

fn timed_job(job: Job, scope: &Scope, meter: Meter, libs: &Libs, out: &mut Vec<Measurement>) {
    match job.kind {
        Kind::Complex => complex_job(job.length, scope, meter, libs, out),
        Kind::Real => real_job(job.length, scope, meter, libs, out),
    };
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

/// The jobs that have a noisy row in `p`: the kinds and lengths to measure again (UI-5).
pub fn noisy_jobs(p: &Profile) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.noisy) {
        if let Some(kind) = Kind::from_name(&m.kind)
            && !jobs.iter().any(|j| j.kind == kind && j.length == m.length)
        {
            jobs.push(Job { kind, length: m.length });
        }
    }
    jobs
}

/// Puts each row of `rows` in place of the noisy row of `p` with the same kind, length, library,
/// instruction set, class and threads, and returns how many it replaced (UI-5). Rows that were not
/// noisy stay as they were, and a row of `rows` without a noisy match is not used.
pub fn replace_noisy(p: &mut Profile, rows: &[Measurement]) -> usize {
    let same = |a: &Measurement, b: &Measurement| {
        a.kind == b.kind && a.length == b.length && a.library == b.library && a.isa == b.isa && a.class == b.class && a.threads == b.threads
    };
    let mut replaced = 0;
    for new in rows {
        if let Some(old) = p.measurements.iter_mut().find(|m| m.noisy && same(m, new)) {
            *old = new.clone();
            replaced += 1;
        }
    }
    replaced
}

/// [`run`], with the measurements of each job handed out as it ends (UI-1).
pub fn run_live(
    preset: Preset,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    events: &mut dyn FnMut(Event),
) -> Profile {
    let scope = preset.scope(MachineInfo::detect().logical_cpus);
    run_events(preset, &scope, jobs, options, cancel, events)
}

/// [`run_live`] with a scope other than the preset's: a custom run (UI-2).
pub fn run_live_scoped(
    preset: Preset,
    scope: &Scope,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    events: &mut dyn FnMut(Event),
) -> Profile {
    run_events(preset, scope, jobs, options, cancel, events)
}

/// Runs `jobs`. `cancel` is looked at before every sample; the results so far are returned. `progress` is
/// called before each job. With `options.pin_and_raise` the calling thread is pinned and raised for
/// the length of the call, and put back after.
pub fn run(
    preset: Preset,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Profile {
    let scope = preset.scope(MachineInfo::detect().logical_cpus);
    run_scoped(preset, &scope, jobs, options, cancel, progress)
}

/// [`run`] with a scope other than the preset's (the preset only names the run in the profile).
pub fn run_scoped(
    preset: Preset,
    scope: &Scope,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Profile {
    run_events(preset, scope, jobs, options, cancel, &mut |e| {
        if let Event::Started(p) = e {
            progress(p)
        }
    })
}

fn run_events(
    preset: Preset,
    scope: &Scope,
    jobs: &[Job],
    options: &Options,
    cancel: &AtomicBool,
    events: &mut dyn FnMut(Event),
) -> Profile {
    let meter = Meter { sample_seconds: options.sample_seconds, samples: scope.samples, cancel };
    let weights: Vec<f64> = jobs.iter().map(|&j| job_weight(j, scope)).collect();
    let total_weight: f64 = weights.iter().sum();
    let machine = MachineInfo::detect();
    let allowed_cpus = power::allowed_cpus();
    let throttle_start = power::throttle_count();
    let (mut guard, conditions) = if options.pin_and_raise {
        let (g, c) = sched::pin_and_raise();
        (Some(g), c)
    } else {
        (None, sched::Conditions::default())
    };
    let mut power = power::read(allowed_cpus, conditions.pinned_cpu);
    let mut clock = power::ClockWatch::default();
    let libs = Libs { cpp: options.cpp.as_deref(), fftw: options.fftw.as_deref() };
    let mut measurements = Vec::new();
    for (i, &job) in jobs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let fraction = weights[..i].iter().sum::<f64>() / total_weight;
        events(Event::Started(Progress { done: i, total: jobs.len(), kind: job.kind.name(), length: job.length, fraction }));
        let first = measurements.len();
        timed_job(job, scope, meter, &libs, &mut measurements);
        // the clock of the pinned CPU right after it worked (UI-5, D97); not while the pin is let go
        if let (Some(_), Some(cpu)) = (&guard, conditions.pinned_cpu) {
            clock.sample(cpu);
        }
        if !scope.threads.is_empty() && has_thread_rows(job) {
            // the threads of a plan must be free to use other CPUs: let go of the pin for these rows (D82)
            if guard.take().is_some() {
                timed_thread_rows(job, scope, meter, &libs, &mut measurements);
                guard = Some(sched::pin_and_raise().0);
            } else {
                timed_thread_rows(job, scope, meter, &libs, &mut measurements);
            }
        }
        events(Event::Measured(&measurements[first..]));
    }
    drop(guard);
    clock.finish(&mut power);
    if let (Some(a), Some(b)) = (throttle_start, power::throttle_count()) {
        power.throttle_events = Some(b.saturating_sub(a));
    }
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
        machine,
        Settings {
            preset: preset.name().to_string(),
            kinds,
            lengths,
            pin_and_raise: options.pin_and_raise,
            pinned_cpu: conditions.pinned_cpu,
            priority_raised: conditions.priority_raised,
            power,
            cpp_backend: options.cpp.as_ref().map(|c| c.requested_backend().name().to_string()),
        },
        libraries,
        measurements,
    )
}
