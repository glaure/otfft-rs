//! Real FFT of `otfft-rs` against `realfft`, power-of-two lengths (README step 5, PLN-6).
//!
//! Both transforms are out of place with a caller-owned work buffer where they need one and no
//! scaling, so the timings compare the transform and not the allocation. The outputs differ:
//! `otfft-rs` writes all `N` bins of the spectrum, as the C++ library does (D41), `realfft` writes
//! `N/2 + 1` (the rest is the conjugate mirror). The inverse destroys its input in both libraries;
//! the benchmark does not restore it (the values grow, which does not change the time), except for
//! the imaginary parts of bin 0 and bin `N/2`, which `realfft` checks.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use otfft_rs::{Complex, RealFft};
use realfft::RealFftPlanner;
use std::hint::black_box;

const LENGTHS: [usize; 17] = [4, 5, 6, 8, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22, 23];

fn input(n: usize) -> Vec<f64> {
    (0..n).map(|i| (i as f64 * 0.37).sin()).collect()
}

fn bench_forward(c: &mut Criterion) {
    let mut group = c.benchmark_group("real_fwd");
    for log2n in LENGTHS {
        let n = 1usize << log2n;
        group.throughput(Throughput::Elements(n as u64));
        let data = input(n);

        let plan = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        group.bench_with_input(BenchmarkId::new("otfft-rs", n), &n, |b, _| {
            b.iter(|| plan.fwd0(black_box(&data), &mut y))
        });

        let plan = RealFftPlanner::<f64>::new().plan_fft_forward(n);
        let mut x = data.clone();
        let mut y = plan.make_output_vec();
        let mut scratch = plan.make_scratch_vec();
        group.bench_with_input(BenchmarkId::new("realfft", n), &n, |b, _| {
            b.iter(|| plan.process_with_scratch(black_box(&mut x), &mut y, &mut scratch).unwrap())
        });
    }
    group.finish();
}

fn bench_inverse(c: &mut Criterion) {
    let mut group = c.benchmark_group("real_inv");
    for log2n in LENGTHS {
        let n = 1usize << log2n;
        group.throughput(Throughput::Elements(n as u64));
        let data = input(n);

        // the spectrum of `data`, all `n` bins for `otfft-rs`, the first `n/2 + 1` for `realfft`
        let plan = RealFft::new(n).unwrap();
        let mut spectrum = vec![Complex::default(); n];
        plan.fwd0(&data, &mut spectrum);

        let mut x = spectrum.clone();
        let mut y = vec![0.0; n];
        group.bench_with_input(BenchmarkId::new("otfft-rs", n), &n, |b, _| {
            b.iter(|| {
                x[0].im = 0.0;
                x[n / 2].im = 0.0;
                plan.inv(black_box(&mut x), &mut y)
            })
        });

        let plan = RealFftPlanner::<f64>::new().plan_fft_inverse(n);
        let mut x: Vec<_> =
            spectrum[..n / 2 + 1].iter().map(|v| realfft::num_complex::Complex::new(v.re, v.im)).collect();
        let mut y = plan.make_output_vec();
        let mut scratch = plan.make_scratch_vec();
        group.bench_with_input(BenchmarkId::new("realfft", n), &n, |b, _| {
            b.iter(|| {
                x[0].im = 0.0;
                x[n / 2].im = 0.0;
                plan.process_with_scratch(black_box(&mut x), &mut y, &mut scratch).unwrap()
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_forward, bench_inverse);
criterion_main!(benches);
