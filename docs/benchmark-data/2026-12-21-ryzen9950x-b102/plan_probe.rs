//! Scratch (not kept in `examples/`): the plans a caller gets, `Avx2` (`new`) against `Avx512` (D153, D154).
//! Usage: plan_probe ROUNDS SECONDS [LOG2N...]
//! Per round and length: `ComplexFft::new(n)` against `ComplexFft::with_isa(n, Avx512).with_threads(1)`, and
//! `RealFft::new(n)` against `RealFft::with_kernel_isa(n, default_for_isa(n / 2, Avx512), Avx512).with_threads(1)`;
//! forward, `Scale::Unitary` (complex) and `Scale::None` (real), `scratch_len()` work space (complex), order alternating by round. Prints
//! `round,log2n,transform,plan,ns` lines.

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, RealFft, Scale};

fn run_for(secs: f64, n: usize, mut f: impl FnMut()) -> f64 {
    f();
    let t0 = std::time::Instant::now();
    let mut calls = 0u64;
    let batch = (1 << 20) / n.max(1) + 1;
    while t0.elapsed().as_secs_f64() < secs {
        for _ in 0..batch {
            f();
        }
        calls += batch as u64;
    }
    t0.elapsed().as_secs_f64() * 1e9 / calls as f64
}

fn complex(plan: &ComplexFft, secs: f64) -> f64 {
    let n = plan.len();
    let mut x: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64, (i % 5) as f64)).collect();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    run_for(secs, n, || plan.process(&mut x, &mut scratch, Direction::Forward, Scale::Unitary).unwrap())
}

fn real(plan: &RealFft, n: usize, secs: f64) -> f64 {
    let x: Vec<f64> = (0..n).map(|i| (i % 7) as f64 - 3.0).collect();
    let mut y = vec![Complex::default(); n];
    run_for(secs, n, || plan.process_fwd(&x, &mut y, Scale::None).unwrap())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rounds: usize = a[1].parse().unwrap();
    let secs: f64 = a[2].parse().unwrap();
    let logs: Vec<u32> = if a.len() > 3 { a[3..].iter().map(|v| v.parse().unwrap()).collect() } else { (6..=22).collect() };
    assert!(Isa::Avx512.is_available() && Isa::detect() == Isa::Avx2);
    println!("round,log2n,transform,plan,ns");
    for round in 0..rounds {
        for &log in &logs {
            let n = 1usize << log;
            let mut order = [false, true];
            if round % 2 == 1 {
                order.reverse();
            }
            for wide in order {
                let (name, ns) = if wide {
                    ("avx512", complex(&ComplexFft::with_isa(n, Isa::Avx512).unwrap().with_threads(1), secs))
                } else {
                    ("new", complex(&ComplexFft::new(n).unwrap(), secs))
                };
                println!("{round},{log},complex,{name},{ns:.1}");
            }
            for wide in order {
                let (name, ns) = if wide {
                    let k = Kernel::default_for_isa(n / 2, Isa::Avx512);
                    ("avx512", real(&RealFft::with_kernel_isa(n, k, Isa::Avx512).unwrap().with_threads(1), n, secs))
                } else {
                    ("new", real(&RealFft::new(n).unwrap(), n, secs))
                };
                println!("{round},{log},real,{name},{ns:.1}");
            }
        }
    }
}
