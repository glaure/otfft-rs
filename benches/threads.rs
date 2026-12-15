//! The fused two-phase transform on 1 to 12 threads against the plain plan (README step 7, D48, PLN-5).
//!
//! In place, forward, no scaling, with a caller-owned scratch buffer. The thread counts are those
//! of `THREADS` that the machine has. The result shows the length from which more threads win.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use otfft_rs::{Complex, ComplexFft, Direction, Scale};
use std::hint::black_box;
use std::time::Duration;

const LENGTHS: [usize; 9] = [12, 14, 16, 17, 18, 19, 20, 21, 22];
const THREADS: [usize; 5] = [1, 2, 4, 8, 12];

fn bench(c: &mut Criterion) {
    let available = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut group = c.benchmark_group("threads");
    group.warm_up_time(Duration::from_millis(300));
    group.measurement_time(Duration::from_secs(1));
    for log2n in LENGTHS {
        let n = 1usize << log2n;
        group.throughput(Throughput::Elements(n as u64));
        let data: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.37).sin(), 0.0)).collect();
        {
            let plan = ComplexFft::new(n).unwrap();
            let mut x = data.clone();
            let mut scratch = vec![Complex::default(); n];
            group.bench_with_input(BenchmarkId::new("plain", n), &n, |b, _| {
                b.iter(|| plan.process(black_box(&mut x), &mut scratch, Direction::Forward, Scale::None).unwrap())
            });
        }
        for threads in THREADS.into_iter().filter(|&t| t <= available) {
            let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
            let mut x = data.clone();
            let mut scratch = vec![Complex::default(); n];
            group.bench_with_input(BenchmarkId::new(format!("{threads} threads"), n), &n, |b, _| {
                b.iter(|| {
                    plan.process(black_box(&mut x), &mut scratch, Direction::Forward, Scale::None).unwrap()
                })
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
