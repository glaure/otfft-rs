//! The threads of a two-phase plan, kept between calls (D108).
//!
//! `Pool::new(k)` starts nothing; the first `run` starts `k` threads, which then wait on a condition
//! variable until the next call. Each thread is kept on a core of its own where the system lets it
//! (`affinity`): a kept thread stays where it was first placed, and two on one core made a plan slower
//! for its whole life (B60). `run(f)` gives the threads `f(1)` to `f(k)`, runs `f(0)` on the calling
//! thread and returns once all of them have returned. The pool is dropped with its plan: the threads are
//! told to stop and joined.
//!
//! `f` borrows the buffers of the call, so it is not `'static`: the threads get a pointer to it with its
//! lifetime erased. That is sound because `run` does not return, not even by a panic, before every thread
//! has finished with `f` (see `Wait`). A call that finds the pool in use by another call (a plan shared
//! between threads) runs on `std::thread::scope` instead, as before D108.

use crate::affinity;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::thread::{self, JoinHandle};

/// The job of a call: `f(i)` for thread `i`.
type Job<'a> = dyn Fn(usize) + Sync + 'a;

/// What the threads and the caller share.
struct State {
    /// The job of the current call, valid while `pending > 0` (see `Pool::run`).
    job: Option<*const Job<'static>>,
    /// Counts the calls; a thread runs a job once per new value.
    generation: u64,
    /// Threads still running the job of this call.
    pending: usize,
    /// A thread's part of the job panicked.
    panicked: bool,
    stop: bool,
}

// SAFETY: `job` points to a `Sync` closure, and only while the call that set it waits in `run`.
unsafe impl Send for State {}

struct Inner {
    state: Mutex<State>,
    /// Signals a new job or `stop` to the threads.
    start: Condvar,
    /// Signals `pending == 0` to the caller.
    done: Condvar,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        // a panic is caught before it could poison the lock; take the state as it is anyway
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// `k` threads, started on the first call and kept until the pool is dropped.
pub(crate) struct Pool {
    threads: usize,
    inner: Arc<Inner>,
    /// Held by a call for its length: one call at a time uses the threads.
    busy: Mutex<()>,
    handles: Mutex<Vec<JoinHandle<()>>>,
}

/// A clone gets threads of its own, started on its first call.
impl Clone for Pool {
    fn clone(&self) -> Self {
        Pool::new(self.threads)
    }
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pool").field("threads", &self.threads).finish()
    }
}

impl Pool {
    /// A pool of `threads` threads besides the caller's; none is started yet.
    pub(crate) fn new(threads: usize) -> Self {
        let state = State { job: None, generation: 0, pending: 0, panicked: false, stop: false };
        Pool {
            threads,
            inner: Arc::new(Inner { state: Mutex::new(state), start: Condvar::new(), done: Condvar::new() }),
            busy: Mutex::new(()),
            handles: Mutex::new(Vec::new()),
        }
    }

    /// Runs `f(0)` on the calling thread and `f(1)` to `f(threads)` on the pool's threads, and returns
    /// when all have returned. A panic in any of them is raised again here, after all have returned.
    pub(crate) fn run(&self, f: &Job<'_>) {
        if self.threads == 0 {
            return f(0);
        }
        let _busy = match self.busy.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            // another call is using the threads: start threads of our own for this one
            Err(TryLockError::WouldBlock) => {
                return thread::scope(|s| {
                    for i in 1..=self.threads {
                        s.spawn(move || f(i));
                    }
                    f(0);
                });
            }
        };
        self.start_threads();
        // SAFETY: only the lifetime is erased. The threads use the pointer only between here and the
        // moment they decrement `pending`, and `Wait` below keeps this function from returning or
        // unwinding before `pending` is 0, so `f` outlives every use.
        let job: *const Job<'static> = unsafe { std::mem::transmute::<*const Job<'_>, *const Job<'static>>(f) };
        {
            let mut st = self.inner.lock();
            st.job = Some(job);
            st.generation += 1;
            st.pending = self.threads;
            st.panicked = false;
        }
        self.inner.start.notify_all();

        /// Waits for the threads when dropped, so that even an unwinding `f(0)` leaves only after them.
        struct Wait<'a>(&'a Inner);
        impl Drop for Wait<'_> {
            fn drop(&mut self) {
                let mut st = self.0.lock();
                while st.pending > 0 {
                    st = self.0.done.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                st.job = None;
            }
        }
        let wait = Wait(&self.inner);
        f(0);
        drop(wait);
        if self.inner.lock().panicked {
            panic!("a thread of the two-phase transform panicked");
        }
    }

    fn start_threads(&self) {
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        if !handles.is_empty() {
            return;
        }
        // one core per thread, from the CPUs the caller may use, the caller's own core last
        let cores = affinity::cores(self.threads).filter(|c| !c.is_empty());
        for i in 1..=self.threads {
            let inner = Arc::clone(&self.inner);
            let core = cores.as_ref().map(|c| c[(i - 1) % c.len()].clone());
            let h = thread::Builder::new()
                .name(format!("otfft-{i}"))
                .spawn(move || {
                    if let Some(core) = core {
                        affinity::pin(&core);
                    }
                    worker(&inner, i)
                })
                .expect("start a thread of the two-phase transform");
            handles.push(h);
        }
    }
}

/// Thread `i`: waits for a new job, runs `job(i)`, reports it done; until `stop`.
fn worker(inner: &Inner, i: usize) {
    let mut seen = 0;
    loop {
        let job = {
            let mut st = inner.lock();
            while st.generation == seen && !st.stop {
                st = inner.start.wait(st).unwrap_or_else(|e| e.into_inner());
            }
            if st.stop {
                return;
            }
            seen = st.generation;
            st.job.expect("a job with the new generation")
        };
        // SAFETY: the caller of `run` set `job` for this generation and waits until `pending` is 0,
        // which this thread makes happen only after its last use of `job` below.
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { (*job)(i) })).is_ok();
        let mut st = inner.lock();
        st.panicked |= !ok;
        st.pending -= 1;
        if st.pending == 0 {
            inner.done.notify_one();
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.inner.lock().stop = true;
        self.inner.start.notify_all();
        for h in self.handles.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pool;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn every_index_runs_once_per_call_and_the_threads_are_kept() {
        let pool = Pool::new(5);
        for call in 0..50 {
            let hits: Vec<AtomicUsize> = (0..6).map(|_| AtomicUsize::new(0)).collect();
            pool.run(&|i| {
                hits[i].fetch_add(call + 1, Ordering::Relaxed);
            });
            assert!(hits.iter().all(|h| h.load(Ordering::Relaxed) == call + 1));
        }
        assert_eq!(pool.handles.lock().unwrap().len(), 5);
    }

    #[test]
    fn a_pool_shared_between_threads_runs_every_call() {
        let pool = Pool::new(3);
        let total = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..25 {
                        pool.run(&|_| {
                            total.fetch_add(1, Ordering::Relaxed);
                        });
                    }
                });
            }
        });
        assert_eq!(total.load(Ordering::Relaxed), 4 * 25 * 4);
    }

    #[test]
    fn a_panic_in_a_thread_reaches_the_caller_and_the_pool_still_works() {
        let pool = Pool::new(2);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.run(&|i| assert_ne!(i, 2))));
        assert!(r.is_err());
        let n = AtomicUsize::new(0);
        pool.run(&|_| {
            n.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(n.load(Ordering::Relaxed), 3);
    }

    /// D108: on Linux each kept thread runs on a core of its own, inside the CPUs the caller may use.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_threads_are_spread_over_the_cores_the_caller_may_use() {
        use crate::affinity::{CpuSet, allowed, cores};
        let (Some(mine), Some(cores)) = (allowed(), cores(usize::MAX)) else { return };
        let k = (cores.len() - 1).max(1);
        let pool = Pool::new(k);
        let seen: Vec<std::sync::Mutex<Option<CpuSet>>> = (0..=k).map(|_| std::sync::Mutex::new(None)).collect();
        pool.run(&|i| *seen[i].lock().unwrap() = allowed());
        let sets: Vec<CpuSet> = seen[1..].iter().map(|s| s.lock().unwrap().clone().unwrap()).collect();
        for (a, s) in sets.iter().enumerate() {
            assert!(s.0.iter().zip(mine.0).all(|(w, m)| w & !m == 0), "inside the caller's CPUs");
            if cores.len() > 1 {
                for t in &sets[a + 1..] {
                    assert!(s.0.iter().zip(t.0).all(|(x, y)| x & y == 0), "two threads on one core");
                }
            }
        }
    }

    #[test]
    fn no_threads_runs_on_the_caller_only() {
        let pool = Pool::new(0);
        let n = AtomicUsize::new(0);
        pool.run(&|i| {
            assert_eq!(i, 0);
            n.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(n.load(Ordering::Relaxed), 1);
        assert!(pool.handles.lock().unwrap().is_empty());
    }
}
