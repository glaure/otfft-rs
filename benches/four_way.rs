//! otfft-rs, RustFFT (and `realfft`) and FFTW through its Rust binding, in the method of the C++
//! benchmark of the fork (`benchmarks/bench.cpp`), so that the output can be put next to the
//! C++ program's: one forward, unnormalised transform, plan built beforehand, one thread,
//! "resident" input (the input is not written between runs, except that a transform in place
//! destroys its input, which is refilled every 64 runs), the median of 7 samples of at least 2 ms.
//! Complex: otfft-rs and RustFFT in place, FFTW out of place (`FFTW_MEASURE`, no planning limit).
//! Real: otfft-rs `fwd0` (all N bins), `realfft` and FFTW `r2c` (N / 2 + 1 bins). Every result is
//! checked against RustFFT (or against FFTW for the real transforms) before it is timed.
//!
//! `cargo bench --features fftw --bench four_way -- [--kinds complex,real] [--sizes pow2,smooth,prime]
//! [--min-n N] [--max-n N] [--lib otfft-rs|rustfft|fftw]`; CSV on stdout, progress on stderr.

#[path = "support/fftw.rs"]
#[allow(dead_code)] // the binding is shared with `vs_fftw` and `tests/fftw.rs`
mod fftw;

use fftw::{FftwPlan, FftwReal, Planning};
use otfft_rs::{Complex, ComplexFft, Direction, RealFft, Scale};
use realfft::RealFftPlanner;
use rustfft::{FftPlanner, num_complex::Complex64};
use std::hint::black_box;
use std::time::Instant;

const REFILL: usize = 64;

/// The median over 7 samples, in ns per run. `f(true)` refills the input, `f(false)` runs.
fn measure<F: FnMut(bool)>(mut f: F) -> f64 {
    f(true);
    f(false);
    f(false);
    let t0 = Instant::now();
    let mut k = 0usize;
    while t0.elapsed().as_secs_f64() < 0.002 || k < 1 {
        f(false);
        k += 1;
        if k.is_multiple_of(REFILL) {
            f(true);
        }
    }
    let per = t0.elapsed().as_secs_f64() / k as f64;
    let reps = ((0.002 / per).ceil() as usize).max(1);
    let mut v: Vec<f64> = (0..7)
        .map(|_| {
            f(true);
            let s = Instant::now();
            for i in 0..reps {
                f(false);
                if (i + 1).is_multiple_of(REFILL) {
                    f(true);
                }
            }
            s.elapsed().as_secs_f64() * 1e9 / reps as f64
        })
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[3]
}

/// Random numbers in [-1, 1] (xorshift; the same for every library and every run).
fn random(n: usize) -> Vec<f64> {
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

fn rel_error(a: impl Iterator<Item = (f64, f64)>, b: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for ((ar, ai), (br, bi)) in a.zip(b) {
        num += (ar - br).powi(2) + (ai - bi).powi(2);
        den += br * br + bi * bi;
    }
    (num / den.max(1e-300)).sqrt()
}

fn complex(lib: &str, cat: &str, n: usize) {
    let r = random(2 * n);
    let src: Vec<Complex> = r.as_chunks::<2>().0.iter().map(|p| Complex::new(p[0], p[1])).collect();
    let src64: Vec<Complex64> = src.iter().map(|c| Complex64::new(c.re, c.im)).collect();
    let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
    let mut want = src64.clone();
    plan.process(&mut want);
    let want_it = || want.iter().map(|c| (c.re, c.im));
    let emit = |name: &str, ns: f64| println!("{name},complex,{cat},{n},{ns:.1}");
    if lib == "all" || lib == "otfft-rs" {
        let fft = ComplexFft::new(n).unwrap();
        let mut x = src.clone();
        let mut w = vec![Complex::default(); fft.scratch_len()];
        fft.process(&mut x, &mut w, Direction::Forward, Scale::None).unwrap();
        assert!(rel_error(x.iter().map(|c| (c.re, c.im)), want_it()) < 1e-9, "otfft-rs n={n}");
        let ns = measure(|re| {
            if re {
                x.copy_from_slice(&src)
            } else {
                fft.process(&mut x, &mut w, Direction::Forward, Scale::None).unwrap()
            }
        });
        emit("otfft-rs", ns);
    }
    if lib == "all" || lib == "rustfft" {
        let mut sc = vec![Complex64::new(0.0, 0.0); plan.get_inplace_scratch_len()];
        let mut z = src64.clone();
        let ns = measure(|re| {
            if re {
                z.copy_from_slice(&src64)
            } else {
                plan.process_with_scratch(&mut z, &mut sc)
            }
        });
        emit("rustfft", ns);
    }
    if lib == "all" || lib == "fftw" {
        let mut f = FftwPlan::new(n, Planning::Measure);
        let pairs: Vec<[f64; 2]> = src.iter().map(|c| [c.re, c.im]).collect();
        f.copy_input(&pairs);
        f.execute();
        assert!(rel_error(f.output(), want_it()) < 1e-9, "fftw n={n}");
        let ns = measure(|re| {
            if !re {
                f.execute();
                black_box(());
            }
        });
        emit("fftw", ns);
    }
}

fn real(lib: &str, cat: &str, n: usize) {
    let x = random(n);
    let emit = |name: &str, ns: f64| println!("{name},real,{cat},{n},{ns:.1}");
    let mut f = FftwReal::new(n, Planning::Measure);
    f.copy_input(&x);
    f.execute();
    let want: Vec<(f64, f64)> = f.output().collect();
    if lib == "all" || lib == "otfft-rs" {
        let fft = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        fft.fwd0(&x, &mut y);
        assert!(rel_error(y.iter().take(n / 2 + 1).map(|c| (c.re, c.im)), want.iter().copied()) < 1e-9, "otfft-rs real n={n}");
        emit("otfft-rs", measure(|re| if !re { fft.fwd0(&x, &mut y) }));
    }
    if lib == "all" || lib == "realfft" {
        let plan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
        let mut sc = plan.make_scratch_vec();
        let mut out = plan.make_output_vec();
        let mut input = x.clone();
        plan.process_with_scratch(&mut input, &mut out, &mut sc).unwrap();
        assert!(rel_error(out.iter().map(|c| (c.re, c.im)), want.iter().copied()) < 1e-9, "realfft n={n}");
        let ns = measure(|re| {
            if re {
                input.copy_from_slice(&x)
            } else {
                plan.process_with_scratch(&mut input, &mut out, &mut sc).unwrap()
            }
        });
        emit("realfft", ns);
    }
    if lib == "all" || lib == "fftw" {
        emit("fftw", measure(|re| if !re { f.execute() }));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--bench").collect();
    let get = |name: &str, default: &str| {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or(default.to_string())
    };
    let kinds = get("--kinds", "complex,real");
    let cats = get("--sizes", "pow2,smooth,prime");
    let lib = get("--lib", "all");
    let min_n: usize = get("--min-n", "2").parse().unwrap();
    let max_n: usize = get("--max-n", "4194304").parse().unwrap();
    let mut sizes: Vec<(&str, usize)> = Vec::new();
    if cats.contains("pow2") {
        sizes.extend((1..=22).map(|e| ("pow2", 1usize << e)));
    }
    if cats.contains("smooth") {
        sizes.extend([480, 1000, 3000, 10080, 100000, 1000000].map(|n| ("smooth", n)));
    }
    if cats.contains("prime") {
        sizes.extend([1009, 10007, 100003].map(|n| ("prime", n)));
    }
    println!("library,kind,category,n,median_ns");
    for (cat, n) in sizes.into_iter().filter(|&(_, n)| n >= min_n && n <= max_n) {
        eprintln!("# {cat} n={n}");
        if kinds.contains("complex") {
            complex(&lib, cat, n);
        }
        if kinds.contains("real") && n % 2 == 0 {
            real(&lib, cat, n);
        }
    }
}
