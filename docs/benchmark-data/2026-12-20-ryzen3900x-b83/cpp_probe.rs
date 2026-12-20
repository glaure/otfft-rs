//! Scratch (not kept): the C++ OTFFT's complex `fwd0` at one length in a loop, for `perf`.
//! Usage: cpp_probe LIB BACKEND LOG2N SECONDS
use otfft_bench_core::cpp::{Backend, Cpp};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let lib = Cpp::load(std::path::Path::new(&a[1])).unwrap().with_backend(Backend::from_name(&a[2]).unwrap()).unwrap();
    let n = 1usize << a[3].parse::<u32>().unwrap();
    let secs: f64 = a[4].parse().unwrap();
    let plan = lib.complex_plan(n).unwrap();
    let mut buf = lib.buffer(2 * n).unwrap();
    for (i, v) in buf.as_mut_slice().iter_mut().enumerate() { *v = (i % 7) as f64; }
    let t0 = std::time::Instant::now();
    let mut calls = 0u64;
    while t0.elapsed().as_secs_f64() < secs {
        for _ in 0..64 { plan.fwd0(&mut buf).unwrap(); }
        calls += 64;
    }
    eprintln!("C++ {} 2^{}: {:.1} ns/call", plan.isa(), a[3], t0.elapsed().as_secs_f64() * 1e9 / calls as f64);
}
