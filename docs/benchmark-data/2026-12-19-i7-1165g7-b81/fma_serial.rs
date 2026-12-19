//! Scratch (not kept in `examples/`; its source is kept with the data of B81): in one process, each case
//! timed for all its variants right after each other, the order rotated every round, so that drift of the
//! machine (heat, background load) hits all variants alike. One thread, pinned, raised priority (D76).
//! Usage: cargo run --release -p otfft-bench-core --example fma_serial -- ROUNDS OUT.csv
//!
//! Part `serial` (B81): `new` against the same plan without the one-thread two-phase transform
//! (`with_threads(0)`) and the plain plan of the default class with `Avx2Fma` (`with_isa`); complex
//! 2^16 to 2^23, real 2^17 to 2^23 (`RealFft::new` against `with_threads(0)`).
//! Part `class` (B81): every class with `Avx2` and with `Avx2Fma` (`with_kernel_isa`, plain plans),
//! complex 2^6 to 2^22, real 2^7 to 2^23.
//! Forward, no scale; complex in place with a buffer of `scratch_len()`, real `n` in, `n` out.
//! Each output is checked against the first variant of its case (1e-9 n in every bin).

use otfft_bench_core::sched;
use otfft_bench_measure::measure_samples;
use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, RealFft, Scale};
use std::io::Write;
use std::sync::atomic::AtomicBool;

const SAMPLE_SECONDS: f64 = 0.02;
const SAMPLES: usize = 5;

enum Plan {
    C(ComplexFft),
    R(RealFft),
}

struct Case {
    part: &'static str,
    kind: &'static str,
    n: usize,
    class: String,
    variants: Vec<&'static str>,
}

fn plan(kind: &str, n: usize, class: &str, variant: &str) -> Plan {
    let kernel = Kernel::ALL.iter().copied().find(|k| otfft_rs::kernel_name(*k) == class);
    match (kind, variant, kernel) {
        ("complex", "new", _) => Plan::C(ComplexFft::new(n).unwrap()),
        ("complex", "plain", _) => Plan::C(ComplexFft::new(n).unwrap().with_threads(0)),
        ("complex", "plain-fma", _) => Plan::C(ComplexFft::with_isa(n, Isa::Avx2Fma).unwrap()),
        ("complex", "avx2", Some(k)) => Plan::C(ComplexFft::with_kernel_isa(n, k, Isa::Avx2).unwrap()),
        ("complex", "avx2fma", Some(k)) => Plan::C(ComplexFft::with_kernel_isa(n, k, Isa::Avx2Fma).unwrap()),
        ("real", "new", _) => Plan::R(RealFft::new(n).unwrap()),
        ("real", "plain", _) => Plan::R(RealFft::new(n).unwrap().with_threads(0)),
        ("real", "avx2", Some(k)) => Plan::R(RealFft::with_kernel_isa(n, k, Isa::Avx2).unwrap()),
        ("real", "avx2fma", Some(k)) => Plan::R(RealFft::with_kernel_isa(n, k, Isa::Avx2Fma).unwrap()),
        _ => panic!("no variant {kind} {variant} {class}"),
    }
}

/// Median time in ns and the output of one call.
fn time(p: &Plan, n: usize) -> (f64, Vec<Complex>) {
    let no = AtomicBool::new(false);
    let src: Vec<Complex> = (0..n).map(|i| Complex::new(((i * 7919) % 1000) as f64 / 1000.0 - 0.5, ((i * 104729) % 997) as f64 / 997.0 - 0.5)).collect();
    match p {
        Plan::C(f) => {
            let mut x = src.clone();
            let mut scratch = vec![Complex::default(); f.scratch_len()];
            let s = measure_samples(
                |refill| {
                    if refill {
                        x.copy_from_slice(&src)
                    } else {
                        f.process(&mut x, &mut scratch, Direction::Forward, Scale::None).unwrap()
                    }
                },
                SAMPLE_SECONDS,
                SAMPLES,
                &no,
            )
            .unwrap();
            x.copy_from_slice(&src);
            f.process(&mut x, &mut scratch, Direction::Forward, Scale::None).unwrap();
            (s.median(), x)
        }
        Plan::R(f) => {
            let input: Vec<f64> = src.iter().map(|c| c.re).collect();
            let mut y = vec![Complex::default(); n];
            let s = measure_samples(|refill| if !refill { f.process_fwd(&input, &mut y, Scale::None).unwrap() }, SAMPLE_SECONDS, SAMPLES, &no)
                .unwrap();
            (s.median(), y)
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (rounds, out) = (args[1].parse::<usize>().unwrap(), &args[2]);
    assert!(Isa::Avx2Fma.is_available(), "needs AVX2 and FMA");
    assert_eq!(Isa::detect(), Isa::Avx2);
    let mut cases = Vec::new();
    for e in 16..=23 {
        cases.push(Case { part: "serial", kind: "complex", n: 1 << e, class: String::new(), variants: vec!["plain", "new", "plain-fma"] });
    }
    for e in 17..=23 {
        cases.push(Case { part: "serial", kind: "real", n: 1 << e, class: String::new(), variants: vec!["plain", "new"] });
    }
    for (kind, lo, hi) in [("complex", 6, 22), ("real", 7, 23)] {
        for e in lo..=hi {
            for &k in Kernel::ALL {
                cases.push(Case { part: "class", kind, n: 1 << e, class: otfft_rs::kernel_name(k), variants: vec!["avx2", "avx2fma"] });
            }
        }
    }
    let mut f = std::fs::File::create(out).unwrap();
    writeln!(f, "round,part,kind,n,class,variant,position,ns").unwrap();
    let (_guard, conditions) = sched::pin_and_raise();
    eprintln!("pinned {:?}, raised {}", conditions.pinned_cpu, conditions.priority_raised);
    for r in 0..rounds {
        let t0 = std::time::Instant::now();
        for c in &cases {
            let v = c.variants.len();
            let mut reference: Option<Vec<Complex>> = None;
            let mut rows = Vec::new();
            for pos in 0..v {
                let name = c.variants[(pos + r) % v];
                let p = plan(c.kind, c.n, &c.class, name);
                let (ns, y) = time(&p, c.n);
                drop(p);
                match &reference {
                    None => reference = Some(y),
                    Some(want) => {
                        let d = y.iter().zip(want).map(|(a, b)| (*a - *b).abs()).fold(0.0, f64::max);
                        assert!(d < 1e-9 * c.n as f64, "{} {} {} {name}: differs by {d}", c.kind, c.n, c.class);
                    }
                }
                rows.push((name, pos, ns));
            }
            for (name, pos, ns) in rows {
                writeln!(f, "{},{},{},{},{},{name},{pos},{ns:.1}", r + 1, c.part, c.kind, c.n, c.class).unwrap();
            }
        }
        f.flush().unwrap();
        eprintln!("round {} done in {:.0} s", r + 1, t0.elapsed().as_secs_f64());
    }
}
