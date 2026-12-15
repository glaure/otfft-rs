//! Lengths that are not a power of two (README step 6, D44, D45) against RustFFT: mixed radix for
//! the prime factors 2, 3, 5 and 7, Bluestein for any other prime factor. In place, forward, no
//! scaling, with a caller-owned scratch buffer. The real FFT of even lengths (D53) against `realfft`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use otfft_rs::{Complex, ComplexFft, Direction, RealFft, Scale};
use realfft::RealFftPlanner;
use rustfft::{FftPlanner, num_complex::Complex64};
use std::hint::black_box;
use std::time::Duration;

/// Lengths with the prime factors 2, 3, 5 and 7 only (mixed radix).
const SMOOTH: [usize; 9] = [12, 60, 360, 1000, 5040, 10_080, 59_049, 100_000, 1_000_000];
/// Lengths with a prime factor above 7 (Bluestein).
const OTHER: [usize; 10] = [11, 13, 22, 101, 1009, 4001, 10_007, 46_189, 100_003, 1_000_003];

fn input(n: usize) -> Vec<(f64, f64)> {
    (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect()
}

fn run(c: &mut Criterion, name: &str, lengths: &[usize]) {
    let mut group = c.benchmark_group(name);
    group.warm_up_time(Duration::from_millis(300));
    group.measurement_time(Duration::from_secs(1));
    for &n in lengths {
        group.throughput(Throughput::Elements(n as u64));
        let data = input(n);

        let plan = ComplexFft::new(n).unwrap();
        let mut x: Vec<Complex> = data.iter().map(|&(re, im)| Complex::new(re, im)).collect();
        let mut scratch = vec![Complex::default(); plan.scratch_len()];
        group.bench_with_input(BenchmarkId::new("otfft-rs", n), &n, |b, _| {
            b.iter(|| plan.process(black_box(&mut x), &mut scratch, Direction::Forward, Scale::None).unwrap())
        });

        let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
        let mut x: Vec<Complex64> = data.iter().map(|&(re, im)| Complex64::new(re, im)).collect();
        let mut scratch = vec![Complex64::default(); plan.get_inplace_scratch_len()];
        group.bench_with_input(BenchmarkId::new("rustfft", n), &n, |b, _| {
            b.iter(|| plan.process_with_scratch(black_box(&mut x), &mut scratch))
        });
    }
    group.finish();
}

/// Even lengths for the real FFT (D53): the half is mixed radix, or Bluestein for the last two.
const REAL: [usize; 7] = [24, 120, 1000, 10_080, 100_000, 20_014, 200_006];

fn real(c: &mut Criterion) {
    let mut group = c.benchmark_group("real_other");
    group.warm_up_time(Duration::from_millis(300));
    group.measurement_time(Duration::from_secs(1));
    for &n in &REAL {
        group.throughput(Throughput::Elements(n as u64));
        let data: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin()).collect();
        let plan = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        group.bench_with_input(BenchmarkId::new("otfft-rs", n), &n, |b, _| b.iter(|| plan.fwd0(black_box(&data), &mut y)));
        let plan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
        let mut x = data.clone();
        let mut out = plan.make_output_vec();
        let mut scratch = plan.make_scratch_vec();
        group.bench_with_input(BenchmarkId::new("realfft", n), &n, |b, _| {
            b.iter(|| plan.process_with_scratch(black_box(&mut x), &mut out, &mut scratch).unwrap())
        });
    }
    group.finish();
}

fn bench(c: &mut Criterion) {
    run(c, "mixed_radix", &SMOOTH);
    run(c, "bluestein", &OTHER);
    real(c);
}

criterion_group!(benches, bench);
criterion_main!(benches);
