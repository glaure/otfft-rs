//! `ffttune`: measure which algorithm class is the fastest for each power-of-two length on this
//! machine, print the table, and with `--out` write a tuning file that `Tuning::load` reads
//! (README step 8, D47). Port of the idea of the C++ `tools/ffttune`.
//!
//! ```text
//! cargo run --release --bin ffttune -- [--isa NAME] [--min-log N] [--max-log N]
//!                                      [--repeats R] [--batch-ms MS] [--out FILE]
//! ```

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, Scale, Tuning, isa_from_name, isa_name, kernel_name};
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

struct Options {
    isa: Isa,
    min_log: u32,
    max_log: u32,
    repeats: usize,
    batch_ms: f64,
    out: Option<String>,
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: ffttune [--isa {}] [--min-log N] [--max-log N]\n               [--repeats R] [--batch-ms MS] [--out FILE]",
        Isa::ALL.iter().map(|&i| isa_name(i)).collect::<Vec<_>>().join("|")
    );
    ExitCode::FAILURE
}

fn parse(args: &[String]) -> Option<Options> {
    let mut o = Options { isa: Isa::detect(), min_log: 1, max_log: 22, repeats: 9, batch_ms: 20.0, out: None };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = it.next()?;
        match a.as_str() {
            "--isa" => o.isa = isa_from_name(v)?,
            "--min-log" => o.min_log = v.parse().ok()?,
            "--max-log" => o.max_log = v.parse().ok()?,
            "--repeats" => o.repeats = v.parse().ok()?,
            "--batch-ms" => o.batch_ms = v.parse().ok()?,
            "--out" => o.out = Some(v.clone()),
            _ => return None,
        }
    }
    (o.min_log >= 1 && o.max_log <= 26 && o.min_log <= o.max_log && o.repeats >= 1 && o.batch_ms > 0.0).then_some(o)
}

fn signal(n: usize) -> Vec<Complex> {
    (0..n).map(|i| Complex::new((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect()
}

/// Microseconds of one forward and one inverse transform (both scaled by `1/sqrt(N)`, so the data
/// keep their size), the median of `repeats` batches of about `batch_ms` milliseconds.
fn time(plan: &ComplexFft, x: &mut [Complex], scratch: &mut [Complex], repeats: usize, batch_ms: f64) -> f64 {
    let pair = |x: &mut [Complex], scratch: &mut [Complex]| {
        plan.process(x, scratch, Direction::Forward, Scale::Unitary).unwrap();
        plan.process(x, scratch, Direction::Inverse, Scale::Unitary).unwrap();
    };
    let start = Instant::now();
    pair(black_box(&mut *x), scratch);
    let one = start.elapsed().as_secs_f64().max(1e-9);
    let iterations = ((batch_ms * 1e-3 / one) as usize).max(1);
    let mut samples: Vec<f64> = (0..repeats)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..iterations {
                pair(black_box(&mut *x), scratch);
            }
            start.elapsed().as_secs_f64() * 1e6 / iterations as f64
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

/// Whether the forward transform of every class agrees with that of the first one.
fn results_agree(isa: Isa, n: usize) -> Vec<bool> {
    let input = signal(n);
    let mut reference: Option<Vec<Complex>> = None;
    Kernel::ALL
        .iter()
        .map(|&k| {
            let plan = ComplexFft::with_kernel_isa(n, k, isa).unwrap();
            let mut x = input.clone();
            let mut scratch = vec![Complex::default(); n];
            plan.process(&mut x, &mut scratch, Direction::Forward, Scale::None).unwrap();
            let reference = reference.get_or_insert_with(|| x.clone());
            x.iter().zip(reference.iter()).all(|(a, b)| (*a - *b).abs() <= 1e-9 * n as f64)
        })
        .collect()
}

fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(o) = parse(&args) else { return usage() };
    if !o.isa.is_available() {
        eprintln!("ffttune: the instruction set {} is not available on this CPU", isa_name(o.isa));
        return ExitCode::FAILURE;
    }
    println!("# ffttune: {}, median of {} batches of about {} ms", isa_name(o.isa), o.repeats, o.batch_ms);
    println!("# microseconds of one forward and one inverse transform; '-' = the result differs from Dif4's");
    print!("{:>6}", "log2N");
    for &k in Kernel::ALL {
        print!(" {:>10}", kernel_name(k));
    }
    println!("  fastest");

    let mut tuning = Tuning::new();
    let mut ties = Vec::new();
    for log2n in o.min_log..=o.max_log {
        let n = 1usize << log2n;
        let agree = results_agree(o.isa, n);
        let mut x = signal(n);
        let mut scratch = vec![Complex::default(); n];
        let times: Vec<Option<f64>> = Kernel::ALL
            .iter()
            .zip(&agree)
            .map(|(&k, &ok)| {
                ok.then(|| {
                    let plan = ComplexFft::with_kernel_isa(n, k, o.isa).unwrap();
                    time(&plan, &mut x, &mut scratch, o.repeats, o.batch_ms)
                })
            })
            .collect();
        let best = (0..times.len()).filter(|&i| times[i].is_some()).min_by(|&a, &b| times[a].unwrap().total_cmp(&times[b].unwrap()));
        let Some(best) = best else {
            eprintln!("ffttune: no class gives the same result as Dif4 at 2^{log2n}");
            return ExitCode::FAILURE;
        };
        let best_time = times[best].unwrap();
        // a runner-up within 5%: the choice is not reliable
        let tie = times.iter().enumerate().any(|(i, t)| i != best && t.is_some_and(|t| t < best_time * 1.05));
        print!("{log2n:>6}");
        for t in &times {
            match t {
                Some(t) => print!(" {:>10.*}", if *t < 100.0 { 3 } else { 0 }, t),
                None => print!(" {:>10}", "-"),
            }
        }
        println!("  {}{}", kernel_name(Kernel::ALL[best]), if tie { " (tie within 5%)" } else { "" });
        tuning.set(o.isa, log2n, Kernel::ALL[best]);
        if tie {
            ties.push(log2n);
        }
    }

    if let Some(path) = &o.out {
        let comments = vec![
            "written by ffttune; read it with Tuning::load".to_string(),
            format!("cpu: {}", cpu_model()),
            format!("{}, median of {} batches of about {} ms, one thread", isa_name(o.isa), o.repeats, o.batch_ms),
            format!("a runner-up within 5% at log2 N = {ties:?}: the choice is not reliable there"),
        ];
        if let Err(e) = std::fs::write(path, tuning.to_text(&comments)) {
            eprintln!("ffttune: cannot write {path}: {e}");
            return ExitCode::FAILURE;
        }
        // the library has to accept what was written, and give back the table
        match Tuning::load(path) {
            Ok(t) if t == tuning => println!("\n# wrote {path} and the library accepts it"),
            Ok(_) => {
                eprintln!("ffttune: the library reads {path} differently from what was written");
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("ffttune: the library rejects {path}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
