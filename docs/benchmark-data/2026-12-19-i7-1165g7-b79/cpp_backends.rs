//! Scratch (not kept): the C++ OTFFT's AVX2 and AVX-512 backends timed in one process, case by case,
//! the order swapped every round, so that drift of the machine (heat, background load) hits both alike.
//! Usage: cargo run --release -p otfft-bench-core --example cpp_backends -- DLL ROUNDS OUT.csv
//! Forward without scale (`fwd0`), as the app: complex in place, real `n` in, `2n` out.
//! One thread pinned with raised priority (D76); thread rows unpinned (D82).

use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_bench_core::sched;
use otfft_bench_measure::measure_samples;
use std::io::Write;
use std::sync::atomic::AtomicBool;

const SAMPLE_SECONDS: f64 = 0.02;
const SAMPLES: usize = 5;

fn time(cpp: &Cpp, kind: &str, n: usize, threads: usize) -> (f64, String) {
    let no = AtomicBool::new(false);
    if kind == "complex" {
        let plan = cpp.complex_plan_threads(n, threads).expect("plan");
        let mut buf = cpp.buffer(2 * n).unwrap();
        let src: Vec<f64> = (0..2 * n).map(|i| ((i * 7919) % 1000) as f64 / 1000.0 - 0.5).collect();
        let s = measure_samples(
            |refill| {
                if refill {
                    buf.as_mut_slice().copy_from_slice(&src)
                } else {
                    plan.fwd0(&mut buf).unwrap()
                }
            },
            SAMPLE_SECONDS,
            SAMPLES,
            &no,
        )
        .unwrap();
        (s.median(), plan.isa().to_string())
    } else {
        let plan = cpp.real_plan_threads(n, threads).expect("plan");
        let mut input = cpp.buffer(n).unwrap();
        for (i, v) in input.as_mut_slice().iter_mut().enumerate() {
            *v = ((i * 7919) % 1000) as f64 / 1000.0 - 0.5;
        }
        let mut out = cpp.buffer(2 * n).unwrap();
        let s = measure_samples(|refill| if !refill { plan.fwd0(&input, &mut out).unwrap() }, SAMPLE_SECONDS, SAMPLES, &no)
            .unwrap();
        (s.median(), plan.isa().to_string())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dll, rounds, out) = (&args[1], args[2].parse::<usize>().unwrap(), &args[3]);
    let path = std::path::Path::new(dll);
    let a = Cpp::load(path).unwrap().with_backend(Backend::Avx2).unwrap();
    let b = Cpp::load(path).unwrap().with_backend(Backend::Avx512).unwrap();
    let mut cases = Vec::new();
    for kind in ["complex", "real"] {
        for e in 10..=22 {
            cases.push((kind, 1usize << e, 1usize));
        }
        // the thread rows of the profile runs: complex from 2^16, real from 2^18
        for e in if kind == "complex" { 16..=22 } else { 18..=22 } {
            cases.push((kind, 1usize << e, 4));
        }
    }
    let mut f = std::fs::File::create(out).unwrap();
    writeln!(f, "round,kind,n,threads,first,avx2_ns,avx512_ns,avx2_isa,avx512_isa").unwrap();
    for r in 1..=rounds {
        let avx2_first = r % 2 == 1;
        for &(kind, n, t) in &cases {
            let guard = (t == 1).then(|| sched::pin_and_raise().0);
            let (x, y) = if avx2_first {
                let x = time(&a, kind, n, t);
                (x, time(&b, kind, n, t))
            } else {
                let y = time(&b, kind, n, t);
                (time(&a, kind, n, t), y)
            };
            drop(guard);
            let first = if avx2_first { "avx2" } else { "avx512" };
            writeln!(f, "{r},{kind},{n},{t},{first},{:.1},{:.1},{},{}", x.0, y.0, x.1, y.1).unwrap();
            eprintln!("round {r} {kind} 2^{} t={t}: avx512/avx2 = {:.3}", n.trailing_zeros(), y.0 / x.0);
        }
    }
}
