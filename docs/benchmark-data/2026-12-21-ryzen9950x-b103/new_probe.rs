//! Scratch (not kept in `examples/`): `ComplexFft::new` and `RealFft::new` as a caller gets them, for comparing
//! two builds of the library (D155: `detect()` choosing `Avx512`).
//! Usage: new_probe LABEL SECONDS
//! One round: per length the complex forward transform (`Scale::Unitary`, `scratch_len()` work space) and the real
//! forward one (`Scale::None`), one thread from 2^4 to 2^22, and `with_threads(t)` for t = 4 and 16 from 2^16.
//! Prints `label,log2n,transform,threads,isa,ns` lines.

use otfft_rs::{Complex, ComplexFft, Direction, RealFft, Scale};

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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (label, secs): (&str, f64) = (&a[1], a[2].parse().unwrap());
    for log in 4..=22u32 {
        let n = 1usize << log;
        let counts: &[usize] = if log >= 16 { &[1, 4, 16] } else { &[1] };
        for &t in counts {
            let plan = if t == 1 { ComplexFft::new(n).unwrap() } else { ComplexFft::new(n).unwrap().with_threads(t) };
            let mut x: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64, (i % 5) as f64)).collect();
            let mut scratch = vec![Complex::default(); plan.scratch_len()];
            let ns = run_for(secs, n, || plan.process(&mut x, &mut scratch, Direction::Forward, Scale::Unitary).unwrap());
            println!("{label},{log},complex,{t},{:?},{ns:.1}", plan.isa());
            let real = if t == 1 { RealFft::new(n).unwrap() } else { RealFft::new(n).unwrap().with_threads(t) };
            let xr: Vec<f64> = (0..n).map(|i| (i % 7) as f64 - 3.0).collect();
            let mut y = vec![Complex::default(); n];
            let ns = run_for(secs, n, || real.process_fwd(&xr, &mut y, Scale::None).unwrap());
            println!("{label},{log},real,{t},{:?},{ns:.1}", real.isa());
        }
    }
}
