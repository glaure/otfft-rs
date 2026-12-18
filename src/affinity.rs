//! Spreading the kept threads of a plan over the cores (D108).
//!
//! `cores(k)` gives at most `k` cores of the CPUs the calling thread may use (see `arrange`, D110), with
//! the core the caller runs on last. Thread `i` of a pool then calls `pin(&cores[(i - 1) % cores.len()])` on itself, so
//! no two threads share a core while there are cores enough, and none leaves the CPUs the caller was
//! allowed. Linux (`sched_setaffinity`, the cores from `/sys`) and Windows (`SetThreadAffinityMask`, the
//! cores from `GetLogicalProcessorInformation`, the caller's processor group only). Elsewhere, or when
//! the cores cannot be read, `cores` is `None` and the threads are left where the system puts them.

/// The CPUs of one core: bit `j` of word `j / 64` for CPU `j`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct CpuSet(pub(crate) [u64; 16]);

impl CpuSet {
    #[cfg(any(target_os = "linux", all(windows, target_pointer_width = "64"), test))]
    const EMPTY: CpuSet = CpuSet([0; 16]);

    #[cfg(any(target_os = "linux", all(windows, target_pointer_width = "64"), test))]
    fn contains(&self, cpu: usize) -> bool {
        cpu < 1024 && self.0[cpu / 64] & (1 << (cpu % 64)) != 0
    }

    #[cfg(any(target_os = "linux", test))]
    fn insert(&mut self, cpu: usize) {
        if cpu < 1024 {
            self.0[cpu / 64] |= 1 << (cpu % 64);
        }
    }

    #[cfg(any(target_os = "linux", all(windows, target_pointer_width = "64"), test))]
    fn and(&self, other: &CpuSet) -> CpuSet {
        CpuSet(std::array::from_fn(|i| self.0[i] & other.0[i]))
    }

    #[cfg(any(target_os = "linux", all(windows, target_pointer_width = "64"), test))]
    fn is_empty(&self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }
}

/// The CPU list of the kernel (`0,12`, `0-3,8`), as a set; `None` for anything else.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_list(s: &str) -> Option<CpuSet> {
    let mut set = CpuSet::EMPTY;
    for part in s.trim().split(',').filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?),
            None => {
                let a = part.parse::<usize>().ok()?;
                (a, a)
            }
        };
        if a > b || b >= 1024 {
            return None;
        }
        (a..=b).for_each(|c| set.insert(c));
    }
    (!set.is_empty()).then_some(set)
}

/// The cores for `threads` threads (D110), from `cores` (each the CPUs of one core) cut to `allowed`, without
/// the empty and repeated ones: at most one per thread, chosen one from each group of `groups` (the CPUs
/// that share the last cache) in turn, so that a few threads land in different groups, the group of
/// `current` last and the core of `current` last of all; then given out group by group, so that threads
/// with neighbouring blocks of data share a cache. A core in no group is a group of its own.
#[cfg(any(target_os = "linux", all(windows, target_pointer_width = "64"), test))]
pub(crate) fn arrange(cores: Vec<CpuSet>, groups: &[CpuSet], allowed: &CpuSet, current: Option<usize>, threads: usize) -> Vec<CpuSet> {
    let mut unique: Vec<CpuSet> = Vec::new();
    for core in cores {
        let core = core.and(allowed);
        if !core.is_empty() && !unique.contains(&core) {
            unique.push(core);
        }
    }
    // the cores of each group, the groups in the order of their first core
    let group_of = |core: &CpuSet| groups.iter().position(|g| !g.and(core).is_empty());
    let mut lists: Vec<(Option<usize>, Vec<CpuSet>)> = Vec::new();
    for core in unique {
        let g = group_of(&core);
        match lists.iter_mut().find(|(k, _)| g.is_some() && *k == g) {
            Some((_, list)) => list.push(core),
            None => lists.push((g, vec![core])),
        }
    }
    let own = |list: &Vec<CpuSet>| current.is_some_and(|c| list.iter().any(|s| s.contains(c)));
    if let Some(i) = lists.iter().position(|(_, l)| own(l)) {
        let (k, mut mine) = lists.remove(i);
        // the caller's core last in its group, and the group last
        if let Some(j) = current.and_then(|c| mine.iter().position(|s| s.contains(c))) {
            let core = mine.remove(j);
            mine.push(core);
        }
        lists.push((k, mine));
    }
    // the place of each core: (group, place in its group); choose one core of each group in turn
    let mut turns: Vec<(usize, usize)> = Vec::new();
    let longest = lists.iter().map(|(_, l)| l.len()).max().unwrap_or(0);
    for j in 0..longest {
        turns.extend((0..lists.len()).filter(|&g| j < lists[g].1.len()).map(|g| (g, j)));
    }
    // with groups of different sizes the caller's core may not have come last by itself
    let mine = lists.last().filter(|(_, l)| own(l)).map(|(_, l)| (lists.len() - 1, l.len() - 1));
    if let Some(i) = mine.and_then(|m| turns.iter().position(|&t| t == m)) {
        let m = turns.remove(i);
        turns.push(m);
    }
    turns.truncate(threads.max(1));
    turns.sort_unstable();
    turns.into_iter().map(|(g, j)| lists[g].1[j].clone()).collect()
}

#[cfg(target_os = "linux")]
mod os {
    use super::{CpuSet, arrange, parse_list};

    unsafe extern "C" {
        fn sched_getcpu() -> i32;
        fn sched_getaffinity(pid: i32, size: usize, mask: *mut CpuSet) -> i32;
        fn sched_setaffinity(pid: i32, size: usize, mask: *const CpuSet) -> i32;
    }

    /// The CPUs the calling thread may use.
    pub(crate) fn allowed() -> Option<CpuSet> {
        let mut m = CpuSet::EMPTY;
        // SAFETY: `CpuSet` is a transparent `[u64; 16]` of 128 bytes, the size of `cpu_set_t`, and `size`
        // is that size, so the kernel writes inside `m`; pid 0 is the calling thread.
        (unsafe { sched_getaffinity(0, size_of::<CpuSet>(), &mut m) } == 0).then_some(m)
    }

    pub(crate) fn cores(threads: usize) -> Option<Vec<CpuSet>> {
        let allowed = allowed()?;
        let cores = (0..1024)
            .filter(|&c| allowed.contains(c))
            .map(|c| {
                let p = format!("/sys/devices/system/cpu/cpu{c}/topology/thread_siblings_list");
                std::fs::read_to_string(p).ok().and_then(|s| parse_list(&s))
            })
            .collect::<Option<Vec<_>>>()?;
        // the CPUs that share the last cache of each CPU (the cache index of the highest level)
        let last_cache = |c: usize| {
            let dir = format!("/sys/devices/system/cpu/cpu{c}/cache");
            (0..16)
                .filter_map(|i| {
                    let level = std::fs::read_to_string(format!("{dir}/index{i}/level")).ok()?;
                    let shared = std::fs::read_to_string(format!("{dir}/index{i}/shared_cpu_list")).ok()?;
                    Some((level.trim().parse::<u32>().ok()?, parse_list(&shared)?))
                })
                .max_by_key(|(level, _)| *level)
                .map(|(_, set)| set)
        };
        let groups: Vec<CpuSet> = (0..1024).filter(|&c| allowed.contains(c)).filter_map(last_cache).collect();
        // SAFETY: no arguments; returns the CPU of the calling thread or -1.
        let current = usize::try_from(unsafe { sched_getcpu() }).ok();
        Some(arrange(cores, &groups, &allowed, current, threads))
    }

    /// Lets the calling thread run only on `set`; nothing happens if the system refuses.
    pub(crate) fn pin(set: &CpuSet) {
        // SAFETY: as in `allowed`; the kernel only reads `set`.
        unsafe {
            sched_setaffinity(0, size_of::<CpuSet>(), set);
        }
    }
}

#[cfg(all(windows, target_pointer_width = "64"))]
mod os {
    use super::{CpuSet, arrange};
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetCurrentThread() -> *mut c_void;
        fn GetCurrentProcessorNumber() -> u32;
        fn GetProcessAffinityMask(process: *mut c_void, process_mask: *mut usize, system_mask: *mut usize) -> i32;
        fn SetThreadAffinityMask(thread: *mut c_void, mask: usize) -> usize;
        fn GetLogicalProcessorInformation(buffer: *mut c_void, length: *mut u32) -> i32;
    }

    fn set(mask: u64) -> CpuSet {
        let mut s = CpuSet::EMPTY;
        s.0[0] = mask;
        s
    }

    pub(crate) fn cores(threads: usize) -> Option<Vec<CpuSet>> {
        let (mut process, mut system) = (0usize, 0usize);
        // SAFETY: the pointers are to two local `usize`; the handle is the pseudo-handle of this process.
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } == 0 || process == 0 {
            return None;
        }
        let mut len = 0u32;
        // SAFETY: a null buffer with length 0 asks only for the length, written to the local `len`.
        unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len) };
        if len == 0 {
            return None;
        }
        // records of 32 bytes on x86-64 and AArch64: the processor mask at 0, the relationship at 8
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `len` bytes, 8-aligned, and the call writes at most `len` bytes.
        if unsafe { GetLogicalProcessorInformation(buf.as_mut_ptr().cast(), &mut len) } == 0 {
            return None;
        }
        let records = (len as usize / 32).min(buf.len() / 4);
        let cores: Vec<CpuSet> = (0..records)
            .filter(|&i| buf[4 * i + 1] as u32 == 0) // RelationProcessorCore
            .map(|i| set(buf[4 * i]))
            .collect();
        // RelationCache (2): the cache level is the byte at 16; the groups are the caches of the last level
        let caches: Vec<(u8, u64)> =
            (0..records).filter(|&i| buf[4 * i + 1] as u32 == 2).map(|i| (buf[4 * i + 2] as u8, buf[4 * i])).collect();
        let last = caches.iter().map(|c| c.0).max().unwrap_or(0);
        let groups: Vec<CpuSet> = caches.iter().filter(|c| c.0 == last).map(|c| set(c.1)).collect();
        // SAFETY: no arguments; the number of the CPU in the calling thread's group.
        let current = unsafe { GetCurrentProcessorNumber() } as usize;
        Some(arrange(cores, &groups, &set(process as u64), Some(current), threads))
    }

    pub(crate) fn pin(s: &CpuSet) {
        // SAFETY: the pseudo-handle of the calling thread and an integer mask; a mask the process may not
        // use makes the call fail, which changes nothing.
        unsafe {
            SetThreadAffinityMask(GetCurrentThread(), s.0[0] as usize);
        }
    }
}

#[cfg(not(any(target_os = "linux", all(windows, target_pointer_width = "64"))))]
mod os {
    use super::CpuSet;

    pub(crate) fn cores(_threads: usize) -> Option<Vec<CpuSet>> {
        None
    }

    pub(crate) fn pin(_: &CpuSet) {}
}

pub(crate) use os::{cores, pin};
#[cfg(all(test, target_os = "linux"))]
pub(crate) use os::allowed;

#[cfg(test)]
mod tests {
    use super::{CpuSet, arrange, parse_list};

    fn of(cpus: &[usize]) -> CpuSet {
        let mut s = CpuSet::EMPTY;
        cpus.iter().for_each(|&c| s.insert(c));
        s
    }

    #[test]
    fn the_kernel_lists_are_read() {
        assert_eq!(parse_list("0,12\n"), Some(of(&[0, 12])));
        assert_eq!(parse_list("0-3,8"), Some(of(&[0, 1, 2, 3, 8])));
        assert_eq!(parse_list(""), None);
        assert_eq!(parse_list("3-1"), None);
        assert_eq!(parse_list("x"), None);
    }

    #[test]
    fn the_cores_are_cut_to_the_allowed_cpus_and_the_callers_comes_last() {
        // 4 cores with siblings n and n + 4, no cache groups; the caller may use 0, 1, 4, 6 and runs on 4
        let cores = (0..8).map(|c| of(&[c % 4, c % 4 + 4])).collect();
        let got = arrange(cores, &[], &of(&[0, 1, 4, 6]), Some(4), 8);
        assert_eq!(got, vec![of(&[1]), of(&[6]), of(&[0, 4])]);
    }

    #[test]
    fn a_caller_on_one_cpu_keeps_its_threads_there() {
        let cores = (0..8).map(|c| of(&[c % 4, c % 4 + 4])).collect();
        assert_eq!(arrange(cores, &[], &of(&[2]), Some(2), 8), vec![of(&[2])]);
    }

    /// D110: the Ryzen 9 3900X: 12 cores (siblings n and n + 12) in 4 groups of 3 that share an L3; the
    /// caller on CPU 0. Three threads get a group each; eleven fill the other groups in order, then the
    /// caller's; twelve and more end with the caller's core.
    #[test]
    fn the_cores_are_chosen_from_each_cache_group_in_turn_and_given_out_by_group() {
        let core = |c: usize| of(&[c, c + 12]);
        let groups: Vec<CpuSet> = (0..24).map(|c| { let g = (c % 12) / 3 * 3; of(&[g, g + 1, g + 2, g + 12, g + 13, g + 14]) }).collect();
        let firsts = |threads| {
            let got = arrange((0..24).map(|c| core(c % 12)).collect(), &groups, &of(&(0..24).collect::<Vec<_>>()), Some(0), threads);
            got.iter().map(|s| (0..24).find(|&c| s.contains(c)).unwrap()).collect::<Vec<usize>>()
        };
        assert_eq!(firsts(3), vec![3, 6, 9]);
        assert_eq!(firsts(5), vec![3, 4, 6, 9, 1]);
        assert_eq!(firsts(11), vec![3, 4, 5, 6, 7, 8, 9, 10, 11, 1, 2]);
        assert_eq!(firsts(23), vec![3, 4, 5, 6, 7, 8, 9, 10, 11, 1, 2, 0]);
    }
}
