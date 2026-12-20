//! Scratch (not kept in `examples/`; its source is kept with the data of its benchmark entry): the complex
//! forward transform at 2^16 to 2^18 on several thread counts, otfft-rs (`with_threads(t)`, and the two-phase
//! plan forced with `with_threads_from(t, 0)`) against the C++ OTFFT's `complex_plan_threads(n, t)`. Each cell
//! times the three right after each other, the order rotated every round; the median of SAMPLES runs of
//! SAMPLE_SECONDS each. Unpinned (as the thread rows of B82, D82). `Scale::None`.
//! Usage: thread_probe LIB ROUNDS OUT.csv

use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_rs::{Complex, ComplexFft, Direction, Scale};
use std::io::Write;
use std::time::Instant;

const SAMPLE_SECONDS: f64 = 0.05;
const SAMPLES: usize = 5;

fn time(mut f: impl FnMut()) -> f64 {
    let mut v: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let (t0, mut calls) = (Instant::now(), 0u64);
            while t0.elapsed().as_secs_f64() < SAMPLE_SECONDS {
                f();
                calls += 1;
            }
            t0.elapsed().as_secs_f64() * 1e9 / calls as f64
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[SAMPLES / 2]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let lib = Cpp::load(std::path::Path::new(&a[1])).unwrap().with_backend(Backend::Avx2).unwrap();
    let rounds: usize = a[2].parse().unwrap();
    let mut out = std::fs::File::create(&a[3]).unwrap();
    writeln!(out, "round,log2n,threads,who,ns").unwrap();
    for round in 0..rounds {
        let logs: Vec<u32> = std::env::var("LOGS").map(|v| v.split(' ').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![16, 17, 18]);
        let ts: Vec<usize> = std::env::var("THREADS").map(|v| v.split(' ').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![1, 2, 3, 4, 6, 8, 12, 24]);
        for &log2 in &logs {
            let n = 1usize << log2;
            let input: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64, (i % 5) as f64)).collect();
            for &threads in &ts {
                let mut cells: Vec<(&str, Box<dyn FnMut() -> f64>)> = Vec::new();
                for (who, forced) in [("rust", false), ("rust_forced", true)] {
                    let input = input.clone();
                    cells.push((who, Box::new(move || {
                        let base = ComplexFft::new(n).unwrap();
                        let f = if forced { base.with_threads_from(threads, 0) } else { base.with_threads(threads) };
                        let mut x = input.clone();
                        let mut s = vec![Complex::default(); f.scratch_len()];
                        time(|| f.process(&mut x, &mut s, Direction::Forward, Scale::None).unwrap())
                    })));
                }
                let lib = &lib;
                let input = input.clone();
                cells.push(("cpp", Box::new(move || {
                    let plan = lib.complex_plan_threads(n, threads).unwrap();
                    let mut buf = lib.buffer(2 * n).unwrap();
                    for (i, c) in input.iter().enumerate() {
                        buf.as_mut_slice()[2 * i] = c.re;
                        buf.as_mut_slice()[2 * i + 1] = c.im;
                    }
                    time(|| plan.fwd0(&mut buf).unwrap())
                })));
                let k = cells.len();
                for j in 0..k {
                    let (who, f) = &mut cells[(j + round) % k];
                    let ns = f();
                    writeln!(out, "{round},{log2},{threads},{who},{ns:.1}").unwrap();
                }
            }
        }
        eprintln!("round {} done", round + 1);
    }
}
