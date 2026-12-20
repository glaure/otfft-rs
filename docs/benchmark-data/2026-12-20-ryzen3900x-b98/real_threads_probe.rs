//! Scratch (not kept in `examples/`): the real FFT of 2^LOG2N on T threads, `with_threads(t)` against the two-phase
//! half plan forced with `with_threads_from(t, 0)`, forward and inverse, alternated ROUNDS times; median of five
//! runs of 0.05 s per cell. Usage: real_threads_probe LOG2N "T T .." ROUNDS
use otfft_rs::{Complex, RealFft, Scale};
use std::time::Instant;

fn time(mut f: impl FnMut()) -> f64 {
    let mut v: Vec<f64> = (0..5)
        .map(|_| {
            let (t0, mut calls) = (Instant::now(), 0u64);
            while t0.elapsed().as_secs_f64() < 0.05 {
                f();
                calls += 1;
            }
            t0.elapsed().as_secs_f64() * 1e6 / calls as f64
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[2]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = 1usize << a[1].parse::<u32>().unwrap();
    let ts: Vec<usize> = a[2].split(' ').map(|x| x.parse().unwrap()).collect();
    let rounds: usize = a[3].parse().unwrap();
    let input: Vec<f64> = (0..n).map(|i| ((i % 13) as f64) - 6.0).collect();
    println!("round,threads,who,dir,us");
    for round in 0..rounds {
        for &t in &ts {
            for (who, forced) in [("with_threads", false), ("forced", true)] {
                let base = RealFft::new(n).unwrap();
                let f = if forced { base.with_threads_from(t, 0) } else { base.with_threads(t) };
                let mut y = vec![Complex::default(); n];
                let mut r = vec![0.0; n];
                let fwd = time(|| f.process_fwd(&input, &mut y, Scale::None).unwrap());
                // in place, scaled by 1/N so that the repeated calls stay finite (checked below)
                let inv = time(|| f.process_inv(&mut y, &mut r, Scale::Length).unwrap());
                assert!(r.iter().all(|v| v.is_finite()), "the repeated inverse left finite values");
                println!("{round},{t},{who},fwd,{fwd:.1}");
                println!("{round},{t},{who},inv,{inv:.1}");
            }
        }
    }
}
