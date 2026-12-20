//! Scratch (not kept): the real forward transform (or, with PROBE_INV=1, the inverse) at one length in a
//! loop, otfft-rs or the C++ OTFFT, for `perf`. The inverse destroys its input, as in the sweep of B82; it is
//! filled once.
//! Usage: real_probe rust|cpp LOG2N SECONDS [LIB]
use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_rs::{Complex, RealFft, Scale};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = 1usize << a[2].parse::<u32>().unwrap();
    let secs: f64 = a[3].parse().unwrap();
    let inv = std::env::var("PROBE_INV").is_ok_and(|v| v == "1");
    let input: Vec<f64> = (0..n).map(|i| ((i * 7919) % 1000) as f64 / 1000.0 - 0.5).collect();
    let t0 = std::time::Instant::now();
    let mut calls = 0u64;
    if a[1] == "rust" {
        let f = RealFft::new(n).unwrap();
        let mut y = vec![Complex::default(); n];
        f.process_fwd(&input, &mut y, Scale::None).unwrap();
        let mut r = vec![0.0; n];
        while t0.elapsed().as_secs_f64() < secs {
            for _ in 0..64 {
                if inv {
                    f.process_inv(&mut y, &mut r, Scale::None).unwrap();
                } else {
                    f.process_fwd(&input, &mut y, Scale::None).unwrap();
                }
            }
            calls += 64;
        }
    } else {
        let lib = Cpp::load(std::path::Path::new(&a[4])).unwrap().with_backend(Backend::Avx2).unwrap();
        let plan = lib.real_plan(n).unwrap();
        let mut x = lib.buffer(n).unwrap();
        x.as_mut_slice().copy_from_slice(&input);
        let mut y = lib.buffer(2 * n).unwrap();
        plan.fwd0(&x, &mut y).unwrap();
        while t0.elapsed().as_secs_f64() < secs {
            for _ in 0..64 {
                if inv {
                    plan.inv(&mut y, &mut x).unwrap();
                } else {
                    plan.fwd0(&x, &mut y).unwrap();
                }
            }
            calls += 64;
        }
    }
    let dir = if inv { "inv" } else { "fwd" };
    eprintln!("{} real {dir} 2^{}: {:.1} ns/call", a[1], a[2], t0.elapsed().as_secs_f64() * 1e9 / calls as f64);
}
