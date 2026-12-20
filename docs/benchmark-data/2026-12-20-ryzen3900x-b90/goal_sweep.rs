//! Scratch (not kept in `examples/`; its source is kept with the data of its benchmark entry): otfft-rs
//! against the C++ OTFFT over the goal's range (D116), as B70, after D119 to D124. Each cell times both
//! libraries right after each other, the order swapped every round, so that drift of the machine hits
//! both alike. One thread pinned with raised priority (D76); thread rows unpinned (D82).
//! Usage: cargo run --release -p otfft-bench-core --example goal_sweep -- LIB BACKEND ROUNDS OUT.csv
//!
//! Complex: `ComplexFft::new(n).with_threads(t)` `process` (buffer of `scratch_len()`) against `fwd0` / `inv`.
//! Real: `RealFft::new(n).with_threads(t)` `process_fwd` / `process_inv` against `fwd0` / `inv`.
//! No scale anywhere. 2^4 to 2^22 on one thread; 2^16 to 2^22 on 4, 12 and 24 threads.

use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_bench_core::sched;
use otfft_bench_measure::measure_samples;
use otfft_rs::{Complex, ComplexFft, Direction, RealFft, Scale};
use std::io::Write;
use std::sync::atomic::AtomicBool;

const SAMPLE_SECONDS: f64 = 0.02;
const SAMPLES: usize = 5;

fn signal(len: usize) -> Vec<f64> {
    (0..len).map(|i| ((i * 7919) % 1000) as f64 / 1000.0 - 0.5).collect()
}

fn rust(kind: &str, dir: &str, n: usize, t: usize) -> f64 {
    let no = AtomicBool::new(false);
    let s = signal(2 * n);
    let src: Vec<Complex> = s.chunks(2).map(|c| Complex::new(c[0], c[1])).collect();
    let samples = if kind == "complex" {
        let f = ComplexFft::new(n).unwrap().with_threads(t);
        let d = if dir == "fwd" { Direction::Forward } else { Direction::Inverse };
        let mut x = src.clone();
        let mut scratch = vec![Complex::default(); f.scratch_len()];
        measure_samples(
            |refill| if refill { x.copy_from_slice(&src) } else { f.process(&mut x, &mut scratch, d, Scale::None).unwrap() },
            SAMPLE_SECONDS,
            SAMPLES,
            &no,
        )
    } else {
        let f = RealFft::new(n).unwrap().with_threads(t);
        if dir == "fwd" {
            let input: Vec<f64> = s[..n].to_vec();
            let mut y = vec![Complex::default(); n];
            measure_samples(|refill| if !refill { f.process_fwd(&input, &mut y, Scale::None).unwrap() }, SAMPLE_SECONDS, SAMPLES, &no)
        } else {
            let mut spec = vec![Complex::default(); n];
            f.process_fwd(&s[..n], &mut spec, Scale::None).unwrap();
            let mut x = spec.clone();
            let mut y = vec![0.0; n];
            measure_samples(
                |refill| if refill { x.copy_from_slice(&spec) } else { f.process_inv(&mut x, &mut y, Scale::None).unwrap() },
                SAMPLE_SECONDS,
                SAMPLES,
                &no,
            )
        }
    };
    samples.unwrap().median()
}

fn cpp(lib: &Cpp, kind: &str, dir: &str, n: usize, t: usize) -> (f64, String) {
    let no = AtomicBool::new(false);
    let s = signal(2 * n);
    if kind == "complex" {
        let plan = lib.complex_plan_threads(n, t).unwrap();
        let mut buf = lib.buffer(2 * n).unwrap();
        let fwd = dir == "fwd";
        let m = measure_samples(
            |refill| {
                if refill {
                    buf.as_mut_slice().copy_from_slice(&s)
                } else if fwd {
                    plan.fwd0(&mut buf).unwrap()
                } else {
                    plan.inv(&mut buf).unwrap()
                }
            },
            SAMPLE_SECONDS,
            SAMPLES,
            &no,
        );
        (m.unwrap().median(), plan.isa().to_string())
    } else {
        let plan = lib.real_plan_threads(n, t).unwrap();
        let mut input = lib.buffer(2 * n).unwrap();
        input.as_mut_slice()[..n].copy_from_slice(&s[..n]);
        let mut out = lib.buffer(2 * n).unwrap();
        let m = if dir == "fwd" {
            measure_samples(|refill| if !refill { plan.fwd0(&input, &mut out).unwrap() }, SAMPLE_SECONDS, SAMPLES, &no)
        } else {
            plan.fwd0(&input, &mut out).unwrap();
            let spec = out.as_slice().to_vec();
            let mut res = lib.buffer(n).unwrap();
            measure_samples(
                |refill| if refill { out.as_mut_slice().copy_from_slice(&spec) } else { plan.inv(&mut out, &mut res).unwrap() },
                SAMPLE_SECONDS,
                SAMPLES,
                &no,
            )
        };
        (m.unwrap().median(), plan.isa().to_string())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (path, backend, rounds, out) = (&args[1], &args[2], args[3].parse::<usize>().unwrap(), &args[4]);
    let lib = Cpp::load(std::path::Path::new(path)).unwrap().with_backend(Backend::from_name(backend).unwrap()).unwrap();
    eprintln!("C++ {}", lib.version());
    let mut cases = Vec::new();
    for kind in ["complex", "real"] {
        for dir in ["fwd", "inv"] {
            for e in 4..=22 {
                cases.push((kind, dir, 1usize << e, 1usize));
            }
            for t in [4, 12, 24] {
                for e in 16..=22 {
                    cases.push((kind, dir, 1usize << e, t));
                }
            }
        }
    }
    let mut f = std::fs::File::create(out).unwrap();
    writeln!(f, "round,kind,dir,n,threads,first,rust_ns,cpp_ns,cpp_isa").unwrap();
    for r in 1..=rounds {
        let t0 = std::time::Instant::now();
        let rust_first = r % 2 == 1;
        for &(kind, dir, n, t) in &cases {
            let guard = (t == 1).then(|| sched::pin_and_raise().0);
            let (a, (b, isa)) = if rust_first {
                let a = rust(kind, dir, n, t);
                (a, cpp(&lib, kind, dir, n, t))
            } else {
                let b = cpp(&lib, kind, dir, n, t);
                (rust(kind, dir, n, t), b)
            };
            drop(guard);
            let first = if rust_first { "rust" } else { "cpp" };
            writeln!(f, "{r},{kind},{dir},{n},{t},{first},{a:.1},{b:.1},{isa}").unwrap();
        }
        f.flush().unwrap();
        eprintln!("round {r} done in {:.0} s", t0.elapsed().as_secs_f64());
    }
}
