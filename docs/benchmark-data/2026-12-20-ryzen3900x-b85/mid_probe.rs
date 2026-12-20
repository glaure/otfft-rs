//! Scratch: each AVX2 middle radix-8 stage of a 2^L plan alone, `src` and `dst` placed as in `process`
//! (data on a page + DOFF, work space GAP values after the data's end). Usage: mid_probe L DOFF GAP
//! Needs a hidden hook in `src/lib.rs` for the run, not committed:
//!     #[doc(hidden)] #[cfg(target_arch = "x86_64")]
//!     pub fn probe_radix8_mid(src: &[Complex], dst: &mut [Complex], twiddle: &[Complex], n: usize, s: usize) {
//!         unsafe { avx2::plain::radix8_mid::<false>(src, dst, twiddle, n, s, false, 1.0) }
//!     }
use otfft_rs::Complex;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let total = 1usize << a[1].parse::<u32>().unwrap();
    let doff: usize = a[2].parse().unwrap();
    let tw: Vec<Complex> = (0..total).map(|k| Complex::expj(-2.0 * std::f64::consts::PI * k as f64 / total as f64)).collect();
    let mut mem = vec![Complex::new(0.5, 0.25); 2 * total + 8192];
    let base = (4096 - (mem.as_ptr() as usize % 4096)) % 4096 / 16 + doff / 16;
    let (x, rest) = mem[base..].split_at_mut(total);
    let gap: usize = a.get(3).map_or(32, |v| v.parse().unwrap());
    let y = &mut rest[gap..gap + total];
    let mut n = total / 8;
    let mut s = 8;
    while n >= 16 {
        for dir in 0..2 {
            let t0 = std::time::Instant::now();
            let mut calls = 0;
            while t0.elapsed().as_secs_f64() < 0.3 {
                for _ in 0..16 {
                    if dir == 0 { otfft_rs::probe_radix8_mid(x, y, &tw, n, s) } else { otfft_rs::probe_radix8_mid(y, x, &tw, n, s) }
                }
                calls += 16;
            }
            let ns = t0.elapsed().as_secs_f64() * 1e9 / calls as f64;
            println!("2^{} n={n} s={s} {}: {:.1} µs, {:.2} ns/value", a[1], if dir == 0 { "x->y" } else { "y->x" }, ns / 1000.0, ns / total as f64);
        }
        n /= 8;
        s *= 8;
    }
}
