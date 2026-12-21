//! Scratch (not kept in `examples/`): `Avx2` against `Avx512` (D153), the same plan in one process.
//! Usage: isa_probe ROUNDS SECONDS [LOG2N...]
//! For each round, length and class (and `new`'s class on the set, named `default`), times `process`
//! (forward, `Scale::Unitary`, a `scratch_len()` work space, plain plan: `with_threads(0)`) with each set in
//! turn, the order alternating by round. Prints `round,log2n,class,isa,ns` lines on stdout.

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, Scale};

fn time(plan: &ComplexFft, secs: f64) -> f64 {
    let n = plan.len();
    let mut x: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64, (i % 5) as f64)).collect();
    let mut scratch = vec![Complex::default(); plan.scratch_len()];
    plan.process(&mut x, &mut scratch, Direction::Forward, Scale::Unitary).unwrap();
    let t0 = std::time::Instant::now();
    let mut calls = 0u64;
    let batch = (1 << 20) / n.max(1) + 1;
    while t0.elapsed().as_secs_f64() < secs {
        for _ in 0..batch {
            plan.process(&mut x, &mut scratch, Direction::Forward, Scale::Unitary).unwrap();
        }
        calls += batch as u64;
    }
    t0.elapsed().as_secs_f64() * 1e9 / calls as f64
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rounds: usize = a[1].parse().unwrap();
    let secs: f64 = a[2].parse().unwrap();
    let logs: Vec<u32> = if a.len() > 3 { a[3..].iter().map(|v| v.parse().unwrap()).collect() } else { (6..=22).collect() };
    assert!(Isa::Avx512.is_available());
    println!("round,log2n,class,isa,ns");
    for round in 0..rounds {
        for &log in &logs {
            let n = 1usize << log;
            let mut classes: Vec<Option<Kernel>> = vec![None];
            classes.extend(Kernel::ALL.iter().copied().map(Some));
            for class in classes {
                let mut isas = [Isa::Avx2, Isa::Avx512];
                if round % 2 == 1 {
                    isas.reverse();
                }
                for isa in isas {
                    let k = class.unwrap_or_else(|| Kernel::default_for_isa(n, isa));
                    let plan = ComplexFft::with_kernel_isa(n, k, isa).unwrap().with_threads(0);
                    let ns = time(&plan, secs);
                    let name = class.map_or("default".to_string(), otfft_rs::kernel_name);
                    println!("{round},{log},{name},{isa:?},{ns:.1}");
                }
            }
        }
    }
}
