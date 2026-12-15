//! The shortest lengths (README steps 3 and 5, D49): the plan of `ComplexFft::new` (straight-line
//! transforms for 2 to 16) and the same length with the stages of `Dif4` (`with_kernel_isa`), against
//! RustFFT; the real FFT against `realfft`. In place, forward, no scaling, caller-owned scratch.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, RealFft, Scale};
use realfft::RealFftPlanner;
use rustfft::{FftPlanner, num_complex::Complex64};
use std::hint::black_box;
use std::time::Duration;

fn complex(c: &mut Criterion) {
    let mut group = c.benchmark_group("small_complex");
    group.warm_up_time(Duration::from_millis(300));
    group.measurement_time(Duration::from_secs(1));
    for n in [2usize, 4, 8, 16, 32, 64] {
        let data: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
        let isa = Isa::detect();
        for (name, plan) in [
            ("otfft-rs", ComplexFft::new(n).unwrap()),
            ("otfft-rs-stages", ComplexFft::with_kernel_isa(n, Kernel::Dif4, isa).unwrap()),
        ] {
            let mut x = data.clone();
            let mut scratch = vec![Complex::default(); n];
            group.bench_with_input(BenchmarkId::new(name, n), &n, |b, _| {
                b.iter(|| plan.process(black_box(&mut x), &mut scratch, Direction::Forward, Scale::None).unwrap())
            });
        }
        let plan = FftPlanner::<f64>::new().plan_fft_forward(n);
        let mut x: Vec<Complex64> = data.iter().map(|v| Complex64::new(v.re, v.im)).collect();
        let mut scratch = vec![Complex64::default(); plan.get_inplace_scratch_len()];
        group.bench_with_input(BenchmarkId::new("rustfft", n), &n, |b, _| {
            b.iter(|| plan.process_with_scratch(black_box(&mut x), &mut scratch))
        });
    }
    group.finish();
}

fn real(c: &mut Criterion) {
    let mut group = c.benchmark_group("small_real");
    group.warm_up_time(Duration::from_millis(300));
    group.measurement_time(Duration::from_secs(1));
    for n in [4usize, 8, 16, 32, 64, 128] {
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

criterion_group!(benches, complex, real);
criterion_main!(benches);
