//! Threaded plans (README step 7, D46): the results are those of the direct sum.

use otfft_rs::{Complex, ComplexFft, Direction, Kernel, Scale};

fn signal(n: usize) -> Vec<Complex> {
    (0..n)
        .map(|i| Complex::new((i as f64 * 0.37).sin() + 0.1 * (i % 7) as f64, (i as f64 * 0.11).cos()))
        .collect()
}

fn direct_bin(x: &[Complex], k: usize, sign: f64) -> Complex {
    let n = x.len();
    let mut s = Complex::default();
    for (j, v) in x.iter().enumerate() {
        let t = (j as u64 * k as u64) % n as u64;
        s = s + *v * Complex::expj(sign * 2.0 * std::f64::consts::PI * t as f64 / n as f64);
    }
    s
}

fn run(plan: &ComplexFft, x: &[Complex], dir: Direction, scale: Scale) -> Vec<Complex> {
    let mut v = x.to_vec();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut v, &mut scratch, dir, scale).unwrap();
    v
}

fn assert_close(got: Complex, want: Complex, n: usize, what: &str) {
    let err = (got - want).abs();
    assert!(err < 1e-9 * n as f64, "{what}: got {got:?} want {want:?} err {err}");
}

#[test]
fn every_length_matches_the_direct_sum_in_both_directions_and_all_scales() {
    for log2n in 2..=11 {
        let n = 1usize << log2n;
        let x = signal(n);
        for threads in [2, 3, 4, 7, 64] {
            let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
            assert_eq!(plan.threads(), threads);
            for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
                for (scale, f) in [
                    (Scale::None, 1.0),
                    (Scale::Length, 1.0 / n as f64),
                    (Scale::Unitary, 1.0 / (n as f64).sqrt()),
                ] {
                    let y = run(&plan, &x, dir, scale);
                    for (k, &got) in y.iter().enumerate() {
                        let want = direct_bin(&x, k, sign);
                        let want = Complex::new(want.re * f, want.im * f);
                        assert_close(got, want, n, &format!("n {n} threads {threads} bin {k}"));
                    }
                }
            }
        }
    }
}

#[test]
fn every_class_works_in_a_threaded_plan() {
    let n = 1 << 10;
    let x = signal(n);
    for &kernel in Kernel::ALL.iter() {
        let plan = ComplexFft::with_kernel(n, kernel).unwrap().with_threads_from(3, 0);
        assert_eq!(plan.kernel(), Some(kernel));
        let y = run(&plan, &x, Direction::Forward, Scale::None);
        for k in (0..n).step_by(13) {
            assert_close(y[k], direct_bin(&x, k, -1.0), n, &format!("{kernel:?} bin {k}"));
        }
    }
}

#[test]
fn large_threaded_transform_matches_the_direct_sum_and_round_trips() {
    let n = ComplexFft::THREADS_MIN_LEN;
    let x = signal(n);
    let plan = ComplexFft::new(n).unwrap().with_threads(4);
    assert_eq!(plan.threads(), 4);
    let y = run(&plan, &x, Direction::Forward, Scale::Length);
    for k in [0, 1, 2, 255, 256, 12345, 65536, 1 << 19, n / 2 + 1, n - 1] {
        let want = direct_bin(&x, k, -1.0);
        assert_close(y[k], Complex::new(want.re / n as f64, want.im / n as f64), n, &format!("bin {k}"));
    }
    let z = run(&plan, &y, Direction::Inverse, Scale::None);
    for (a, b) in z.iter().zip(&x) {
        assert!((*a - *b).abs() < 1e-9);
    }
}

#[test]
fn a_plan_that_cannot_use_threads_stays_on_one() {
    assert_eq!(ComplexFft::new(1 << 10).unwrap().with_threads(4).threads(), 1, "below the minimum");
    assert_eq!(ComplexFft::new(1 << 20).unwrap().with_threads(1).threads(), 1);
    assert_eq!(ComplexFft::new(1 << 20).unwrap().with_threads(0).threads(), 1);
    assert_eq!(ComplexFft::new(2).unwrap().with_threads_from(4, 0).threads(), 1);
    assert_eq!(ComplexFft::new(1).unwrap().with_threads_from(4, 0).threads(), 1);
    assert_eq!(ComplexFft::new(12).unwrap().with_threads_from(4, 0).threads(), 1);
    assert_eq!(ComplexFft::new(13).unwrap().with_threads_from(4, 0).threads(), 1);
    assert_eq!(ComplexFft::new(1 << 20).unwrap().with_threads(4).threads(), 4);
    assert_eq!(ComplexFft::THREADS_MIN_LEN, 1 << 20);
}

#[test]
fn a_threaded_plan_can_be_shared_between_threads() {
    let n = 1 << 12;
    let plan = ComplexFft::new(n).unwrap().with_threads_from(2, 0);
    let x = signal(n);
    let want = run(&plan, &x, Direction::Forward, Scale::None);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let got = run(&plan, &x, Direction::Forward, Scale::None);
                assert_eq!(got, want);
            });
        }
    });
    assert_eq!(run(&plan.clone(), &x, Direction::Forward, Scale::None), want);
}
