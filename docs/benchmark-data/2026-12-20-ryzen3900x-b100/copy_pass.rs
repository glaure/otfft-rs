//! Scratch (not kept in `examples/`): the copy-only two-phase pass of 2^19 (M = 2^10, R = 2^9, strips of 4) on T
//! threads, without otfft-rs: what `phase.cpp` does with OTFFT_NOFFT and OTFFT_NOTW. Buffers 64-byte aligned,
//! tiles allocated once per thread. Knobs: PIN=1 pins thread w to CPU 3w (one per L3 group of a Ryzen 9 3900X).
//! Usage: copy_pass THREADS SECONDS
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};

/// SPIN=1: a barrier that spins (a counter and a generation), as the threads of otfft-rs wait; else `Barrier`.
struct Bar {
    std: Barrier,
    spin: bool,
    n: usize,
    count: AtomicUsize,
    generation: AtomicUsize,
}

impl Bar {
    fn new(n: usize) -> Self {
        Bar { std: Barrier::new(n), spin: std::env::var("SPIN").is_ok(), n, count: AtomicUsize::new(0), generation: AtomicUsize::new(0) }
    }
    fn wait(&self) {
        if !self.spin {
            self.std.wait();
            return;
        }
        let g = self.generation.load(Ordering::Acquire);
        if self.count.fetch_add(1, Ordering::AcqRel) + 1 == self.n {
            self.count.store(0, Ordering::Relaxed);
            self.generation.store(g + 1, Ordering::Release);
        } else {
            while self.generation.load(Ordering::Acquire) == g {
                std::hint::spin_loop();
            }
        }
    }
}
use std::time::Instant;

#[derive(Clone, Copy, Default)]
#[repr(C, align(16))]
struct C2([f64; 2]);

struct P(*mut C2);
unsafe impl Send for P {}
unsafe impl Sync for P {}

fn aligned(n: usize) -> (Vec<C2>, usize) {
    let v = vec![C2::default(); n + 4];
    let o = (0..4).find(|o| (v.as_ptr() as usize + 16 * o) % 64 == 0).unwrap();
    (v, o)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (t, secs): (usize, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    const N: usize = 1 << 19;
    const M: usize = 1 << 10;
    const R: usize = N / M;
    const C: usize = 4;
    let (mut xv, xo) = aligned(N);
    let (mut yv, yo) = aligned(N);
    let (x, y) = (P(xv[xo..].as_mut_ptr()), P(yv[yo..].as_mut_ptr()));
    let pin = std::env::var("PIN").is_ok();
    let t0 = Instant::now();
    let mut calls = 0u64;
    let stop = std::sync::atomic::AtomicBool::new(false);
    // one scope for the whole run, a barrier per phase, as an OpenMP team that is kept
    let bar = Bar::new(t);
    let done = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|s| {
        for w in 0..t {
            let (x, y, bar, stop, done) = (&x, &y, &bar, &stop, &done);
            s.spawn(move || {
                if pin {
                    let mut set: libc_cpu::CpuSet = Default::default();
                    set.set(3 * w);
                    set.apply();
                }
                let fresh = std::env::var("FRESH").is_ok();
                let mut t1 = vec![C2::default(); M * C];
                loop {
                    bar.wait();
                    // FRESH=1: two tiles allocated and zeroed every call, as otfft-rs does
                    let mut _t2 = Vec::new();
                    if fresh {
                        t1 = vec![C2::default(); M * C];
                        _t2 = vec![C2::default(); M * C];
                        std::hint::black_box(&mut _t2);
                    }
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    // phase 1
                    let per = R / C / t * C;
                    for r0 in (w * per..(w + 1) * per).step_by(C) {
                        for m in 0..M {
                            unsafe { std::ptr::copy_nonoverlapping(x.0.add(R * m + r0), t1.as_mut_ptr().add(m * C), C) };
                        }
                        for k in 0..M {
                            unsafe { std::ptr::copy_nonoverlapping(t1.as_ptr().add(k * C), y.0.add(k * R + r0), C) };
                        }
                    }
                    bar.wait();
                    // phase 2
                    let per = M / C / t * C;
                    for k0 in (w * per..(w + 1) * per).step_by(C) {
                        for b in 0..C {
                            for r in 0..R {
                                unsafe { *t1.as_mut_ptr().add(b + C * r) = *y.0.add((k0 + b) * R + r) };
                            }
                        }
                        for q in 0..R {
                            unsafe { std::ptr::copy_nonoverlapping(t1.as_ptr().add(q * C), x.0.add(k0 + q * M), C) };
                        }
                    }
                    if w == 0 {
                        done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        }
        while t0.elapsed().as_secs_f64() < secs {
            // the main thread only paces: the t workers run back to back through the barrier
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    calls += done.load(std::sync::atomic::Ordering::Relaxed);
    let _ = (&mut xv, &mut yv);
    println!("copy_pass 2^19 {t} threads: {:.1} us", t0.elapsed().as_secs_f64() * 1e6 / calls as f64);
}

mod libc_cpu {
    //! The few lines of `sched_setaffinity` this scratch needs (Linux, x86-64).
    #[derive(Default)]
    pub struct CpuSet([u64; 16]);
    unsafe extern "C" {
        fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
    }
    impl CpuSet {
        pub fn set(&mut self, cpu: usize) {
            self.0[cpu / 64] |= 1 << (cpu % 64);
        }
        pub fn apply(&self) {
            unsafe { sched_setaffinity(0, 128, self.0.as_ptr()) };
        }
    }
}
