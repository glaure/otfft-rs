//! Scratch (not kept in `examples/`): one cell of thread_probe in a loop, for perf. B99: it prints per-thread times from
//! `otfft_rs::TWO_PHASE_NS`, a hidden static of 32 counters (`[AtomicU64; 32]`) that a temporary patch of
//! `TwoPhase::run` filled (start, barrier reached, barrier left and end per thread, from the call's start), together
//! with the switches `OTFFT_SHAPE=logm,c` (the shape at 2^19 on threads) and `OTFFT_PHASE=1|2` (skip the other
//! phase); none of it is in the library.
//! Usage: thread_one LIB rust|forced|cpp LOG2N THREADS SECONDS
use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_rs::{Complex, ComplexFft, Direction, Scale};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (who, log2, threads, secs): (&str, u32, usize, f64) = (&a[2], a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let n = 1usize << log2;
    let input: Vec<Complex> = (0..n).map(|i| Complex::new((i % 7) as f64, (i % 5) as f64)).collect();
    let (t0, mut calls) = (Instant::now(), 0u64);
    if who == "cpp" {
        let lib = Cpp::load(std::path::Path::new(&a[1])).unwrap().with_backend(Backend::Avx2).unwrap();
        let plan = lib.complex_plan_threads(n, threads).unwrap();
        let mut buf = lib.buffer(2 * n).unwrap();
        for (i, c) in input.iter().enumerate() {
            buf.as_mut_slice()[2 * i] = c.re;
            buf.as_mut_slice()[2 * i + 1] = c.im;
        }
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs {
            plan.fwd0(&mut buf).unwrap();
            calls += 1;
        }
    } else {
        let base = match std::env::var("TILE").as_deref() {
            Ok("Dif8") => ComplexFft::with_kernel(n, otfft_rs::Kernel::Dif8).unwrap(),
            Ok("Dif16") => ComplexFft::with_kernel(n, otfft_rs::Kernel::Dif16).unwrap(),
            Ok("Dif4") => ComplexFft::with_kernel(n, otfft_rs::Kernel::Dif4).unwrap(),
            _ => ComplexFft::new(n).unwrap(),
        };
        let f = if who == "forced" { base.with_threads_from(threads, 0) } else { base.with_threads(threads) };
        // ALIGN=a: both buffers start `a` bytes past a 64-byte line (16-byte steps); unset: as `Vec` gives them
        let align: Option<usize> = std::env::var("ALIGN").ok().map(|v| v.parse().unwrap());
        let place = |len: usize, buf: &mut Vec<Complex>| -> std::ops::Range<usize> {
            *buf = vec![Complex::default(); len + 8];
            let Some(a) = align else { return 0..len };
            let p = buf.as_ptr() as usize;
            let o = (0..8).find(|o| (p + 16 * o) % 64 == a).unwrap();
            o..o + len
        };
        let (mut xb, mut sb) = (Vec::new(), Vec::new());
        let xr = place(n, &mut xb);
        let sr = place(if std::env::var("SCRATCH_N").is_ok() { n } else { f.scratch_len() }, &mut sb);
        eprintln!("y - x = {} mod 4096", (sb[sr.clone()].as_ptr() as usize).wrapping_sub(xb[xr.clone()].as_ptr() as usize) % 4096);
        xb[xr.clone()].copy_from_slice(&input);
        while t0.elapsed().as_secs_f64() < secs {
            f.process(&mut xb[xr.clone()], &mut sb[sr.clone()], Direction::Forward, Scale::None).unwrap();
            calls += 1;
        }
        eprintln!("x at {} past a line", (xb[xr.clone()].as_ptr() as usize) % 64);
    }
    let at = |i: usize| otfft_rs::TWO_PHASE_NS[i].load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e3 / calls as f64;
    println!("{who} 2^{log2} {threads} threads: {:.1} us", t0.elapsed().as_secs_f64() * 1e6 / calls as f64);
    for w in 0..threads.min(8) {
        println!("   thread {w}: start {:7.1}  at barrier {:7.1}  leaves {:7.1}  end {:7.1} us", at(4 * w), at(4 * w + 1), at(4 * w + 2), at(4 * w + 3));
    }
}
