//! The straight-line transforms for the lengths 2, 4, 8 and 16 (D49) and the register transforms
//! of 16 and 32 with AVX2 (D58): a plan from `new` uses them, a plan with a class
//! (`with_kernel_isa`) runs the stages.

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, Scale};

fn signal(n: usize) -> Vec<Complex> {
    (0..n).map(|i| Complex::new((i as f64 * 0.7).sin() + 0.3, (i as f64 * 1.3).cos() - 0.2 * i as f64)).collect()
}

fn run(plan: &ComplexFft, x: &[Complex], dir: Direction, scale: Scale) -> Vec<Complex> {
    let mut v = x.to_vec();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut v, &mut scratch, dir, scale).unwrap();
    v
}

fn direct(x: &[Complex], sign: f64) -> Vec<Complex> {
    let n = x.len();
    (0..n)
        .map(|k| {
            x.iter().enumerate().fold(Complex::default(), |s, (j, v)| {
                s + *v * Complex::expj(sign * 2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64)
            })
        })
        .collect()
}

#[test]
fn lengths_2_to_32_match_the_direct_sum_in_both_directions_and_all_scales() {
    for n in [2usize, 4, 8, 16, 32] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        for (dir, sign) in [(Direction::Forward, -1.0), (Direction::Inverse, 1.0)] {
            let want = direct(&x, sign);
            for (scale, f) in
                [(Scale::None, 1.0), (Scale::Length, 1.0 / n as f64), (Scale::Unitary, 1.0 / (n as f64).sqrt())]
            {
                let got = run(&plan, &x, dir, scale);
                for (k, (g, w)) in got.iter().zip(&want).enumerate() {
                    let w = Complex::new(w.re * f, w.im * f);
                    assert!((*g - w).abs() < 1e-12 * n as f64, "n {n} {dir:?} {scale:?} bin {k}: {g:?} {w:?}");
                }
            }
        }
    }
}

#[test]
fn they_agree_with_the_stages_of_every_class() {
    for n in [2usize, 4, 8, 16] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        for &kernel in Kernel::ALL {
            let staged = ComplexFft::with_kernel_isa(n, kernel, Isa::Scalar).unwrap();
            for dir in [Direction::Forward, Direction::Inverse] {
                let (a, b) = (run(&plan, &x, dir, Scale::Unitary), run(&staged, &x, dir, Scale::Unitary));
                for (u, v) in a.iter().zip(&b) {
                    assert!((*u - *v).abs() < 1e-12, "n {n} {kernel:?} {dir:?}");
                }
            }
        }
    }
}

#[test]
fn the_round_trip_and_the_scratch_buffer_are_unchanged() {
    for n in [2usize, 4, 8, 16] {
        let x = signal(n);
        let plan = ComplexFft::new(n).unwrap();
        assert_eq!(plan.scratch_len(), n);
        let y = run(&plan, &x, Direction::Forward, Scale::Length);
        let z = run(&plan, &y, Direction::Inverse, Scale::None);
        for (a, b) in z.iter().zip(&x) {
            assert!((*a - *b).abs() < 1e-12, "n {n}");
        }
        // a wrong scratch length is still refused, and the data is untouched
        let mut v = x.clone();
        let mut short = vec![Complex::default(); n - 1];
        assert!(plan.process(&mut v, &mut short, Direction::Forward, Scale::None).is_err());
        assert_eq!(v, x);
    }
}
