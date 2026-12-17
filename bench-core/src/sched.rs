//! Steadier measurements (D76, UI-5): the measuring thread pins itself to the CPU it is running on, so
//! the scheduler cannot move it between a performance and an efficiency core in the middle of a run,
//! and raises its own priority where the system allows it. Both are undone when the guard is dropped.
//! Only the calling thread is touched; the process, other threads, power settings and other programs
//! are not.
//!
//! The system calls are declared here (`unsafe extern`), so the crate needs no dependency for them.
//! Windows: thread affinity mask and thread priority. Linux: `sched_setaffinity` (priority cannot be
//! raised without a privilege, so it is not tried). macOS: no affinity API; the thread asks for the
//! user-interactive quality-of-service class, which prefers the performance cores. Other systems: nothing.

use serde::{Deserialize, Serialize};

/// What the guard managed to do, recorded in the profile (UI-10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conditions {
    /// The logical CPU the thread is pinned to.
    pub pinned_cpu: Option<usize>,
    /// The thread priority (or quality-of-service class) was raised.
    pub priority_raised: bool,
}

/// Undoes the pinning and the priority when dropped.
pub struct Guard {
    restore: imp::Restore,
}

/// Pins the calling thread to its current CPU and raises its priority, as far as the system allows.
pub fn pin_and_raise() -> (Guard, Conditions) {
    let (restore, conditions) = imp::pin_and_raise();
    (Guard { restore }, conditions)
}

impl Drop for Guard {
    fn drop(&mut self) {
        imp::restore(&self.restore);
    }
}

#[cfg(windows)]
mod imp {
    use super::Conditions;
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const THREAD_PRIORITY_HIGHEST: i32 = 2;
    const THREAD_PRIORITY_ERROR_RETURN: i32 = 0x7fff_ffff;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> Handle;
        fn GetCurrentProcessorNumber() -> u32;
        fn SetThreadAffinityMask(thread: Handle, mask: usize) -> usize;
        fn GetThreadPriority(thread: Handle) -> i32;
        fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
        #[cfg(test)]
        fn GetCurrentProcess() -> Handle;
        #[cfg(test)]
        fn GetProcessAffinityMask(process: Handle, process_mask: *mut usize, system_mask: *mut usize) -> i32;
    }

    pub struct Restore {
        old_mask: Option<usize>,
        old_priority: Option<i32>,
    }

    pub fn pin_and_raise() -> (Restore, Conditions) {
        // SAFETY: `GetCurrentThread` returns a pseudo-handle for the calling thread that needs no closing
        // and is valid only on this thread; every call below is made on this thread with that handle and
        // with plain integers, so no memory is read or written through a pointer.
        unsafe {
            let thread = GetCurrentThread();
            let cpu = GetCurrentProcessorNumber() as usize;
            let mut restore = Restore { old_mask: None, old_priority: None };
            let mut conditions = Conditions::default();
            // the mask covers the processor group of the thread; a bit past the word cannot be set
            if cpu < usize::BITS as usize {
                let old = SetThreadAffinityMask(thread, 1usize << cpu);
                if old != 0 {
                    restore.old_mask = Some(old);
                    conditions.pinned_cpu = Some(cpu);
                }
            }
            let old_priority = GetThreadPriority(thread);
            if old_priority != THREAD_PRIORITY_ERROR_RETURN && SetThreadPriority(thread, THREAD_PRIORITY_HIGHEST) != 0 {
                restore.old_priority = Some(old_priority);
                conditions.priority_raised = true;
            }
            (restore, conditions)
        }
    }

    pub fn restore(r: &Restore) {
        // SAFETY: as in `pin_and_raise`: the calling thread's pseudo-handle and integers only. The guard
        // is dropped on the thread that made it (it is not `Send`-carried anywhere by this crate).
        unsafe {
            let thread = GetCurrentThread();
            if let Some(mask) = r.old_mask {
                SetThreadAffinityMask(thread, mask);
            }
            if let Some(p) = r.old_priority {
                SetThreadPriority(thread, p);
            }
        }
    }

    /// The affinity mask of the calling thread, read by setting it to the process mask (test only).
    #[cfg(test)]
    pub fn thread_state() -> (usize, i32) {
        // SAFETY: the pointers are to two local `usize`; the handles are pseudo-handles of this process and thread.
        unsafe {
            let (mut process, mut system) = (0usize, 0usize);
            assert_ne!(GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system), 0);
            let thread = GetCurrentThread();
            let current = SetThreadAffinityMask(thread, process);
            SetThreadAffinityMask(thread, current);
            (current, GetThreadPriority(thread))
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Conditions;

    /// `cpu_set_t`: 1024 bits.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CpuSet([u64; 16]);

    unsafe extern "C" {
        fn sched_getcpu() -> i32;
        fn sched_getaffinity(pid: i32, size: usize, mask: *mut CpuSet) -> i32;
        fn sched_setaffinity(pid: i32, size: usize, mask: *const CpuSet) -> i32;
    }

    pub struct Restore {
        old: Option<CpuSet>,
    }

    pub fn pin_and_raise() -> (Restore, Conditions) {
        let mut conditions = Conditions::default();
        let mut restore = Restore { old: None };
        // SAFETY: `CpuSet` is `repr(C)` with the 128 bytes of a `cpu_set_t`, and `size` is that size, so
        // the kernel reads and writes inside the local variables; pid 0 means the calling thread.
        unsafe {
            let cpu = sched_getcpu();
            let mut old = CpuSet([0; 16]);
            if cpu >= 0 && (cpu as usize) < 1024 && sched_getaffinity(0, size_of::<CpuSet>(), &mut old) == 0 {
                let mut one = CpuSet([0; 16]);
                one.0[cpu as usize / 64] = 1u64 << (cpu as usize % 64);
                if sched_setaffinity(0, size_of::<CpuSet>(), &one) == 0 {
                    restore.old = Some(old);
                    conditions.pinned_cpu = Some(cpu as usize);
                }
            }
        }
        (restore, conditions)
    }

    pub fn restore(r: &Restore) {
        if let Some(old) = &r.old {
            // SAFETY: as in `pin_and_raise`; `old` is a `CpuSet` that `sched_getaffinity` filled.
            unsafe {
                sched_setaffinity(0, size_of::<CpuSet>(), old);
            }
        }
    }

    /// The affinity of the calling thread (test only).
    #[cfg(test)]
    pub fn thread_state() -> [u64; 16] {
        let mut m = CpuSet([0; 16]);
        // SAFETY: as in `pin_and_raise`.
        assert_eq!(unsafe { sched_getaffinity(0, size_of::<CpuSet>(), &mut m) }, 0);
        m.0
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Conditions;

    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    const QOS_CLASS_DEFAULT: u32 = 0x15;

    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }

    pub struct Restore {
        raised: bool,
    }

    pub fn pin_and_raise() -> (Restore, Conditions) {
        // SAFETY: the call takes two integers and changes only the quality-of-service class of the
        // calling thread; it fails with an error code (not a crash) where the thread cannot change it.
        let ok = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) } == 0;
        (Restore { raised: ok }, Conditions { pinned_cpu: None, priority_raised: ok })
    }

    pub fn restore(r: &Restore) {
        if r.raised {
            // SAFETY: as in `pin_and_raise`.
            unsafe {
                pthread_set_qos_class_self_np(QOS_CLASS_DEFAULT, 0);
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod imp {
    use super::Conditions;
    pub struct Restore;
    pub fn pin_and_raise() -> (Restore, Conditions) {
        (Restore, Conditions::default())
    }
    pub fn restore(_: &Restore) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on its own thread, so the test cannot disturb another test's thread.
    fn on_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::spawn(f).join().unwrap()
    }

    #[test]
    fn the_guard_reports_what_it_did_and_a_transform_still_runs() {
        let c = on_thread(|| {
            let (guard, c) = pin_and_raise();
            let fft = otfft_rs::ComplexFft::new(256).unwrap();
            let mut x = vec![otfft_rs::Complex::new(1.0, 0.0); 256];
            fft.fwd_alloc(&mut x);
            assert!((x[0].re - 1.0).abs() < 1e-12, "the DC bin of a constant is 1 after the 1/N scale");
            drop(guard);
            c
        });
        #[cfg(any(windows, target_os = "linux"))]
        assert!(c.pinned_cpu.is_some(), "pinning is expected on Windows and Linux: {c:?}");
        #[cfg(windows)]
        assert!(c.priority_raised, "{c:?}");
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        assert_eq!(c, Conditions::default());
        let _ = c;
    }

    #[cfg(windows)]
    #[test]
    fn windows_pins_to_one_cpu_and_gives_everything_back() {
        on_thread(|| {
            let (mask0, prio0) = imp::thread_state();
            let (guard, c) = pin_and_raise();
            let (mask1, prio1) = imp::thread_state();
            assert_eq!(mask1.count_ones(), 1, "pinned to one CPU");
            assert_eq!(mask1, 1usize << c.pinned_cpu.unwrap());
            assert_eq!(prio1, 2, "THREAD_PRIORITY_HIGHEST");
            drop(guard);
            assert_eq!(imp::thread_state(), (mask0, prio0), "affinity and priority are back");
        });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_pins_to_one_cpu_and_gives_the_affinity_back() {
        on_thread(|| {
            let before = imp::thread_state();
            let (guard, c) = pin_and_raise();
            let during = imp::thread_state();
            assert_eq!(during.iter().map(|w| w.count_ones()).sum::<u32>(), 1, "pinned to one CPU");
            let cpu = c.pinned_cpu.unwrap();
            assert_eq!(during[cpu / 64], 1u64 << (cpu % 64));
            drop(guard);
            assert_eq!(imp::thread_state(), before);
        });
    }
}
