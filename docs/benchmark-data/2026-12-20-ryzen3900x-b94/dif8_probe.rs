//! Scratch (not kept): one kernel at one length in a loop, with the work space placed by hand, for `perf stat`.
//! Usage: dif8_probe KERNEL LOG2N OFFSET_BYTES|pad SECONDS [DATA_OFFSET_BYTES]
//! The data starts on a 4 KB boundary; the work space (exactly `n` values, so `process` uses it as it is)
//! starts `n * 16 + OFFSET_BYTES` bytes after the data's start (OFFSET 0: on the data's 4 KB grid).
//! With `pad` the work space is a buffer of its own of `scratch_len()` values, as a caller allocates it,
//! which `process` moves off the data's 4 KB grid (D124).

use otfft_rs::{Complex, ComplexFft, Direction, Isa, Kernel, Scale};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let k = Kernel::ALL.iter().copied().find(|k| otfft_rs::kernel_name(*k) == a[1]);
    let n = 1usize << a[2].parse::<u32>().unwrap();
    let pad = a[3] == "pad";
    let off: usize = if pad { 0 } else { a[3].parse().unwrap() };
    let secs: f64 = a[4].parse().unwrap();
    let doff: usize = a.get(5).map_or(0, |v| v.parse().unwrap());
    assert!(off.is_multiple_of(16) && doff.is_multiple_of(16));
    let isa = if std::env::var("PROBE_FMA").is_ok() { Isa::Avx2Fma } else { Isa::detect() };
    let f = match k {
        Some(k) => ComplexFft::with_kernel_isa(n, k, isa).unwrap(),
        None => ComplexFft::new(n).unwrap(), // `new`
    };
    let mut mem = vec![Complex::default(); 2 * n + 8192];
    let base = (4096 - (mem.as_ptr() as usize % 4096)) % 4096 / 16 + doff / 16; // first value on a 4 KB boundary
    let (head, rest) = mem[base..].split_at_mut(n);
    let mut own = vec![Complex::default(); f.scratch_len()];
    let scratch = if pad { &mut own[..] } else { &mut rest[off / 16..off / 16 + n] };
    for (i, x) in head.iter_mut().enumerate() {
        *x = Complex::new((i % 7) as f64, (i % 5) as f64);
    }
    let t0 = std::time::Instant::now();
    let mut calls = 0u64;
    while t0.elapsed().as_secs_f64() < secs {
        for _ in 0..64 {
            f.process(head, scratch, Direction::Forward, Scale::None).unwrap();
        }
        calls += 64;
    }
    eprintln!("{} 2^{} off {}: {:.1} ns/call", a[1], a[2], a[3], t0.elapsed().as_secs_f64() * 1e9 / calls as f64);
}
