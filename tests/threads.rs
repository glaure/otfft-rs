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
        for threads in [1, 2, 3, 4, 7, 64] {
            let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
            assert_eq!(plan.threads(), threads);
            assert!(plan.is_two_phase());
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
    let n = 1 << 19;
    let x = signal(n);
    let plan = ComplexFft::new(n).unwrap().with_threads(4);
    assert_eq!(plan.threads(), 4);
    assert!(plan.is_two_phase());
    let y = run(&plan, &x, Direction::Forward, Scale::Length);
    for k in [0, 1, 2, 255, 256, 12345, 65536, 1 << 18, n / 2 + 1, n - 1] {
        let want = direct_bin(&x, k, -1.0);
        assert_close(y[k], Complex::new(want.re / n as f64, want.im / n as f64), n, &format!("bin {k}"));
    }
    let z = run(&plan, &y, Direction::Inverse, Scale::None);
    for (a, b) in z.iter().zip(&x) {
        assert!((*a - *b).abs() < 1e-9);
    }
}

#[test]
fn with_threads_chooses_where_two_phase_pays() {
    let plan = |n: usize, t: usize| ComplexFft::new(n).unwrap().with_threads(t);
    // two or more threads (D117, D149): 4 at 2^16, 5 at 2^17, 3 at 2^18, 2 from 2^19, none below 2^16
    assert!(!plan(1 << 15, 24).is_two_phase());
    assert!(!plan(1 << 16, 3).is_two_phase());
    assert_eq!(plan(1 << 16, 4).threads(), 4);
    assert!(!plan(1 << 17, 4).is_two_phase());
    assert_eq!(plan(1 << 17, 5).threads(), 5);
    assert_eq!(plan(1 << 17, 12).threads(), 12);
    assert!(!plan(1 << 18, 2).is_two_phase());
    assert_eq!(plan(1 << 18, 3).threads(), 3);
    assert!(plan(1 << 18, 4).is_two_phase());
    assert!(plan(1 << 19, 2).is_two_phase());
    assert_eq!(plan(1 << 19, 2).threads(), 2);
    assert_eq!(plan(1 << 22, 12).threads(), 12);
    // one thread: 2^19 to 2^22
    assert!(!plan(1 << 18, 1).is_two_phase());
    assert!(plan(1 << 19, 1).is_two_phase());
    assert!(plan(1 << 20, 1).is_two_phase());
    assert!(plan(1 << 22, 1).is_two_phase());
    assert!(!plan(1 << 23, 1).is_two_phase());
    assert!(plan(1 << 23, 4).is_two_phase());
    // no threads: the plain plan
    assert!(!plan(1 << 20, 0).is_two_phase());
    assert_eq!(plan(1 << 20, 0).threads(), 1);
    assert_eq!(ComplexFft::THREADS_MIN_LEN, 1 << 16);
    assert_eq!(ComplexFft::min_threads(1 << 15), None);
    assert_eq!(ComplexFft::min_threads(1 << 16), Some(4));
    assert_eq!(ComplexFft::min_threads(1 << 17), Some(5));
    assert_eq!(ComplexFft::min_threads(1 << 18), Some(3));
    assert_eq!(ComplexFft::min_threads(1 << 19), Some(2));
    assert_eq!(ComplexFft::SERIAL_TWO_PHASE_LEN, (1 << 19)..=(1 << 22));
}

#[test]
fn a_plan_that_cannot_be_two_phase_stays_plain() {
    assert!(!ComplexFft::new(2).unwrap().with_threads_from(4, 0).is_two_phase());
    assert!(!ComplexFft::new(1).unwrap().with_threads_from(4, 0).is_two_phase());
    assert!(!ComplexFft::new(12).unwrap().with_threads_from(4, 0).is_two_phase());
    assert!(!ComplexFft::new(13).unwrap().with_threads_from(4, 0).is_two_phase());
    assert!(!ComplexFft::new(1 << 10).unwrap().with_threads_from(0, 0).is_two_phase());
    assert!(ComplexFft::new(4).unwrap().with_threads_from(1, 0).is_two_phase());
    assert!(!ComplexFft::new(1 << 10).unwrap().with_threads_from(4, 1 << 11).is_two_phase());
    // asking again with 0 gives the plain plan back
    assert!(!ComplexFft::new(1 << 10).unwrap().with_threads_from(4, 0).with_threads_from(0, 0).is_two_phase());
}

/// D117: the lengths below 2^19 that `with_threads` now runs on threads give the DFT in both directions.
#[test]
fn the_new_threaded_lengths_below_2_19_match_the_direct_sum_and_round_trip() {
    for (log2n, t) in [(16, 6), (17, 12), (18, 3), (18, 24)] {
        let n = 1usize << log2n;
        let plan = ComplexFft::new(n).unwrap().with_threads(t);
        assert_eq!(plan.threads(), t, "2^{log2n}");
        let x = signal(n);
        let y = run(&plan, &x, Direction::Forward, Scale::None);
        for k in [0, 1, 3, 1000, n / 3, n / 2, n - 1] {
            assert_close(y[k], direct_bin(&x, k, -1.0), n, &format!("2^{log2n} on {t} bin {k}"));
        }
        let z = run(&plan, &y, Direction::Inverse, Scale::Length);
        for (a, b) in z.iter().zip(&x) {
            assert!((*a - *b).abs() < 1e-9, "2^{log2n} on {t}");
        }
    }
}

#[test]
fn every_shape_of_the_table_matches_the_direct_sum() {
    // 2^12 to 2^22 cover the shapes of the table (one thread uses wider strips at 2^21 and 2^22);
    // 2^23 and 2^24 are the same code with another shape and are left to the benchmark
    for log2n in 12..=22 {
        let n = 1usize << log2n;
        let x = signal(n);
        let counts: &[usize] = if log2n >= 21 { &[1, 3] } else { &[1, 2, 5] };
        for &threads in counts {
            let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
            let y = run(&plan, &x, Direction::Forward, Scale::Unitary);
            let f = 1.0 / (n as f64).sqrt();
            for k in [0, 1, 3, 100, n / 3, n / 2, n - 1] {
                let want = direct_bin(&x, k, -1.0);
                assert_close(y[k], Complex::new(want.re * f, want.im * f), n, &format!("n {n} threads {threads} bin {k}"));
            }
        }
    }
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

#[test]
fn new_runs_the_two_phase_transform_on_one_thread_where_it_pays() {
    let is = |n: usize| ComplexFft::new(n).unwrap().is_two_phase();
    assert!(!is(1 << 18));
    assert!(is(1 << 19) && is(1 << 20) && is(1 << 21) && is(1 << 22));
    assert!(!is(1 << 23));
    assert_eq!(ComplexFft::new(1 << 21).unwrap().threads(), 1);
    // and the result is the DFT, forward and inverse, with the default scale of `new`
    let n = 1 << 21;
    let plan = ComplexFft::new(n).unwrap();
    let x = signal(n);
    let y = run(&plan, &x, Direction::Forward, Scale::None);
    for k in [0, 1, 7, 4096, 99_999, n / 2, n - 1] {
        assert_close(y[k], direct_bin(&x, k, -1.0), n, &format!("bin {k}"));
    }
    let z = run(&plan, &y, Direction::Inverse, Scale::Length);
    for (a, b) in z.iter().zip(&x) {
        assert!((*a - *b).abs() < 1e-9);
    }
}

/// The shape of 2^19 on one thread (a tile of 512 by 8) gives the DFT, forward and inverse.
#[test]
fn two_to_the_19_on_one_thread_matches_the_direct_sum() {
    let n = 1 << 19;
    let plan = ComplexFft::new(n).unwrap();
    assert!(plan.is_two_phase() && plan.threads() == 1);
    let x = signal(n);
    let y = run(&plan, &x, Direction::Forward, Scale::None);
    for k in [0, 1, 7, 4096, 99_999, n / 2, n - 1] {
        assert_close(y[k], direct_bin(&x, k, -1.0), n, &format!("bin {k}"));
    }
    let z = run(&plan, &y, Direction::Inverse, Scale::Length);
    for (a, b) in z.iter().zip(&x) {
        assert!((*a - *b).abs() < 1e-9);
    }
}

#[test]
fn the_real_fft_of_two_to_the_21_uses_it_and_matches_the_direct_sum() {
    let n = 1usize << 21;
    let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.1 * (i % 5) as f64).collect();
    let plan = otfft_rs::RealFft::new(n).unwrap();
    let mut y = vec![Complex::default(); n];
    plan.fwd0(&x, &mut y);
    for k in [0, 1, 5, 1000, n / 4, n / 2, n / 2 + 3, n - 1] {
        let mut want = Complex::default();
        for (j, v) in x.iter().enumerate() {
            let t = (j as u64 * k as u64) % n as u64;
            want = want + Complex::expj(-2.0 * std::f64::consts::PI * t as f64 / n as f64) * Complex::new(*v, 0.0);
        }
        assert_close(y[k], want, n, &format!("real bin {k}"));
    }
    let mut back = vec![0.0; n];
    plan.invn(&mut y, &mut back);
    for (a, b) in back.iter().zip(&x) {
        assert!((a - b).abs() < 1e-9);
    }
}

/// The transform of `x` with the data `xo` values and the work space `yo` values past a 64-byte line.
fn run_at(plan: &ComplexFft, x: &[Complex], dir: Direction, xo: usize, yo: usize) -> Vec<Complex> {
    let n = x.len();
    let at = |v: &Vec<Complex>, o: usize| (4 + o - (v.as_ptr() as usize % 64) / 16) % 4;
    let mut data = vec![Complex::default(); n + 4];
    let mut work = vec![Complex::default(); plan.scratch_len() + 4];
    assert_eq!(data.as_ptr() as usize % 16, 0, "the test needs 16-byte aligned buffers");
    let (dx, dy) = (at(&data, xo), at(&work, yo));
    data[dx..dx + n].copy_from_slice(x);
    plan.process(&mut data[dx..dx + n], &mut work[dy..dy + plan.scratch_len()], dir, Scale::None).unwrap();
    data[dx..dx + n].to_vec()
}

/// D112, D148: the strips start where the rows of the data and of the work space fall on a 64-byte line (from
/// 2^21, with non-temporal stores, and on several threads with at most 2^18 values each) or 16 bytes past one
/// (otherwise), so the column each strip starts at depends on where the buffers lie. Every alignment of both
/// buffers gives the DFT: every bin against the direct sum at 2^10 and 2^12, every bin against the plain plan
/// (itself checked against the direct sum, CFFT-2) and sampled bins against the direct sum from 2^20, on one
/// thread and on several (2^20 on 2 threads: 2^19 values each, past a line; on 4: on a line, strips of 8).
#[test]
fn every_alignment_of_the_buffers_gives_the_dft() {
    let offsets = [(0, 0), (1, 3), (2, 1), (3, 2)];
    for (log2n, threads) in [(10, 1), (10, 2), (12, 3)] {
        let n = 1usize << log2n;
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
        for &(xo, yo) in &offsets {
            for dir in [Direction::Forward, Direction::Inverse] {
                let got = run_at(&plan, &x, dir, xo, yo);
                let sign = if dir == Direction::Forward { -1.0 } else { 1.0 };
                for (k, &g) in got.iter().enumerate() {
                    assert_close(g, direct_bin(&x, k, sign), n, &format!("n {n} threads {threads} at ({xo}, {yo}) {dir:?} bin {k}"));
                }
            }
        }
    }
    for (log2n, threads) in [(20, 1), (20, 2), (20, 4), (21, 1), (21, 3)] {
        let n = 1usize << log2n;
        let x = signal(n);
        let plain = ComplexFft::new(n).unwrap().with_threads(0);
        let plan = ComplexFft::new(n).unwrap().with_threads_from(threads, 0);
        assert!(plan.is_two_phase());
        for dir in [Direction::Forward, Direction::Inverse] {
            let want = run(&plain, &x, dir, Scale::None);
            let sign = if dir == Direction::Forward { -1.0 } else { 1.0 };
            for &(xo, yo) in &offsets {
                let got = run_at(&plan, &x, dir, xo, yo);
                for (k, (&g, &w)) in got.iter().zip(&want).enumerate() {
                    assert_close(g, w, n, &format!("n {n} threads {threads} at ({xo}, {yo}) {dir:?} bin {k}"));
                }
                for k in [0, 1, n / 3, n - 1] {
                    assert_close(got[k], direct_bin(&x, k, sign), n, &format!("n {n} threads {threads} at ({xo}, {yo}) {dir:?} direct bin {k}"));
                }
            }
        }
    }
}
