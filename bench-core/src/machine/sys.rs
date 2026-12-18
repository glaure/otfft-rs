//! What the operating system and the CPU tell about the machine (UI-9): the CPU's vendor and signature,
//! the cores, the caches, the memory, the system version and emulation. No dependencies: the system calls
//! are declared here, as in `sched.rs`. Nothing that identifies the machine or a person is read (UI-11).
//!
//! The parsing is in plain functions over text or bytes, so it is tested on every system with canned
//! input; the reading is per system.

use std::sync::OnceLock;

/// One kind of cache: its level, kind and size, how many logical CPUs share one, and how many there are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawCache {
    pub level: u8,
    /// `data`, `instruction` or `unified`.
    pub kind: &'static str,
    pub size_bytes: u64,
    pub shared_by: Option<usize>,
    pub instances: Option<usize>,
}

/// Everything this module finds; a fact the system does not give is `None` or empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub vendor: Option<String>,
    /// Family, model and stepping (x86-64, from CPUID, with the extended fields applied).
    pub signature: Option<(u32, u32, u32)>,
    /// The `MIDR_EL1` register as hex (AArch64 on Linux).
    pub midr: Option<String>,
    pub physical_cores: Option<usize>,
    pub caches: Vec<RawCache>,
    pub memory_bytes: Option<u64>,
    pub os_version: Option<String>,
    /// What runs this program when it is not the CPU itself (Rosetta, x86-64 emulation on Arm).
    pub emulation: Option<String>,
}

/// The facts of this machine, read once per process: they do not change while it runs.
pub fn facts() -> &'static Facts {
    static FACTS: OnceLock<Facts> = OnceLock::new();
    FACTS.get_or_init(|| {
        let mut f = Facts::default();
        cpu(&mut f);
        os::read(&mut f);
        f
    })
}

#[cfg(target_arch = "x86_64")]
fn cpu(f: &mut Facts) {
    use std::arch::x86_64::__cpuid;
    // CPUID is part of the x86-64 baseline; leaf 0 gives the vendor and the highest leaf, leaf 1 the signature.
    let l0 = __cpuid(0);
    let vendor: Vec<u8> = [l0.ebx, l0.edx, l0.ecx].iter().flat_map(|r| r.to_le_bytes()).collect();
    f.vendor = Some(String::from_utf8_lossy(&vendor).trim_matches(char::from(0)).to_string()).filter(|v| !v.is_empty());
    if l0.eax >= 1 {
        f.signature = Some(x86_signature(__cpuid(1).eax));
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu(_: &mut Facts) {}

/// Family, model and stepping from CPUID leaf 1 `eax`, with the extended family and model as the vendors
/// define them (extended family for family 15, extended model for families 6 and 15).
#[cfg(any(target_arch = "x86_64", test))]
pub fn x86_signature(eax: u32) -> (u32, u32, u32) {
    let stepping = eax & 0xf;
    let base_model = (eax >> 4) & 0xf;
    let base_family = (eax >> 8) & 0xf;
    let family = if base_family == 0xf { base_family + ((eax >> 20) & 0xff) } else { base_family };
    let model = if base_family == 0x6 || base_family == 0xf { base_model | (((eax >> 16) & 0xf) << 4) } else { base_model };
    (family, model, stepping)
}

/// The designer of an Arm core from the implementer byte of `MIDR_EL1` (bits 31 to 24).
#[cfg(any(target_os = "linux", test))]
pub fn arm_implementer(midr: u64) -> String {
    let code = (midr >> 24) & 0xff;
    match code {
        0x41 => "Arm".to_string(),
        0x42 => "Broadcom".to_string(),
        0x43 => "Cavium".to_string(),
        0x46 => "Fujitsu".to_string(),
        0x48 => "HiSilicon".to_string(),
        0x4e => "NVIDIA".to_string(),
        0x51 => "Qualcomm".to_string(),
        0x61 => "Apple".to_string(),
        0xc0 => "Ampere".to_string(),
        other => format!("implementer 0x{other:02x}"),
    }
}

/// The number of CPUs in a Linux CPU list such as `0-2,12-14`.
#[cfg(any(target_os = "linux", test))]
pub fn cpu_list_count(list: &str) -> Option<usize> {
    let mut n = 0;
    for part in list.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b): (usize, usize) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
                n += b.checked_sub(a)? + 1;
            }
            None => {
                part.trim().parse::<usize>().ok()?;
                n += 1;
            }
        }
    }
    (n > 0).then_some(n)
}

/// A size as Linux writes it for a cache: `32K`, `16384K`, `1M`, or bytes.
#[cfg(any(target_os = "linux", test))]
pub fn size_text(s: &str) -> Option<u64> {
    let s = s.trim();
    let (digits, unit) = match s.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((i, _)) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    };
    let n: u64 = digits.parse().ok()?;
    match unit {
        "" | "B" => Some(n),
        "K" | "KB" | "KiB" => n.checked_mul(1 << 10),
        "M" | "MB" | "MiB" => n.checked_mul(1 << 20),
        "G" | "GB" | "GiB" => n.checked_mul(1 << 30),
        _ => None,
    }
}

/// The total memory from `/proc/meminfo` text, in bytes.
#[cfg(any(target_os = "linux", test))]
pub fn meminfo_total(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kb.checked_mul(1024)
}

/// `PRETTY_NAME` from `/etc/os-release` text, without its quotes.
#[cfg(any(target_os = "linux", test))]
pub fn os_release_name(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.starts_with("PRETTY_NAME="))?;
    let v = line["PRETTY_NAME=".len()..].trim().trim_matches('"').trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// The cache kind of a Linux `type` file.
#[cfg(any(target_os = "linux", test))]
pub fn linux_cache_kind(s: &str) -> Option<&'static str> {
    match s.trim() {
        "Data" => Some("data"),
        "Instruction" => Some("instruction"),
        "Unified" => Some("unified"),
        _ => None,
    }
}

/// Cores and caches from the buffer of `GetLogicalProcessorInformation` (Windows x86-64): records of
/// 32 bytes, the processor mask at 0, the relationship at 8, and for a cache (relationship 2) the level at
/// 16, the size at 20 and the type at 24. A cache with the same level, kind and size is counted as one
/// kind with several instances.
#[cfg(any(windows, test))]
pub fn glpi_records(buf: &[u8]) -> (usize, Vec<RawCache>) {
    const RECORD: usize = 32;
    let u32_at = |r: &[u8], at: usize| u32::from_le_bytes(r[at..at + 4].try_into().expect("4 bytes"));
    let mut cores = 0;
    let mut caches: Vec<RawCache> = Vec::new();
    for r in buf.as_chunks::<RECORD>().0 {
        let mask = u64::from_le_bytes(r[0..8].try_into().expect("8 bytes"));
        match u32_at(r, 8) {
            0 => cores += 1,
            2 => {
                let kind = match u32_at(r, 24) {
                    0 => "unified",
                    1 => "instruction",
                    2 => "data",
                    _ => continue, // trace cache
                };
                let (level, size) = (r[16], u64::from(u32_at(r, 20)));
                let shared = mask.count_ones() as usize;
                match caches.iter_mut().find(|c| c.level == level && c.kind == kind && c.size_bytes == size) {
                    Some(c) => c.instances = c.instances.map(|i| i + 1),
                    None => caches.push(RawCache { level, kind, size_bytes: size, shared_by: Some(shared), instances: Some(1) }),
                }
            }
            _ => {}
        }
    }
    caches.sort_by_key(|c| (c.level, c.kind));
    (cores, caches)
}

/// The name of a Windows version from its build: Windows 11 still reports version 10.0.
#[cfg(any(windows, test))]
pub fn windows_name(major: u32, minor: u32, build: u32) -> String {
    let name = if major == 10 && build >= 22000 { "Windows 11".to_string() } else { format!("Windows {major}") };
    format!("{name} ({major}.{minor}.{build})")
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::path::Path;

    pub fn read(f: &mut Facts) {
        read_from(Path::new("/"), f);
    }

    fn text(root: &Path, path: &str) -> Option<String> {
        std::fs::read_to_string(root.join(path)).ok()
    }

    /// Reads below `root` instead of `/`, so a test can give a made-up tree.
    pub fn read_from(root: &Path, f: &mut Facts) {
        let cpu_dir = root.join("sys/devices/system/cpu");
        let cpus: Vec<std::path::PathBuf> = std::fs::read_dir(&cpu_dir)
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .filter(|e| {
                        let name = e.file_name();
                        let name = name.to_string_lossy();
                        name.strip_prefix("cpu").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                    })
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();

        // a core is a pair of package and core id
        let mut cores: Vec<(String, String)> = cpus
            .iter()
            .filter_map(|c| {
                let read = |n: &str| std::fs::read_to_string(c.join("topology").join(n)).ok().map(|s| s.trim().to_string());
                Some((read("physical_package_id")?, read("core_id")?))
            })
            .collect();
        cores.sort();
        cores.dedup();
        f.physical_cores = (!cores.is_empty()).then_some(cores.len());

        // the caches of cpu0, with the instances counted over the different CPU lists of all CPUs
        let cache0 = cpu_dir.join("cpu0/cache");
        let mut indexes: Vec<String> = std::fs::read_dir(&cache0)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("index")).collect())
            .unwrap_or_default();
        indexes.sort();
        for index in indexes {
            let read = |cpu: &Path, n: &str| std::fs::read_to_string(cpu.join("cache").join(&index).join(n)).ok();
            let cpu0 = cpu_dir.join("cpu0");
            let (Some(level), Some(kind), Some(size)) = (
                read(&cpu0, "level").and_then(|l| l.trim().parse::<u8>().ok()),
                read(&cpu0, "type").and_then(|t| linux_cache_kind(&t)),
                read(&cpu0, "size").and_then(|s| size_text(&s)),
            ) else {
                continue;
            };
            let shared_by = read(&cpu0, "shared_cpu_list").and_then(|l| cpu_list_count(&l));
            let mut lists: Vec<String> = cpus.iter().filter_map(|c| read(c, "shared_cpu_list")).map(|l| l.trim().to_string()).collect();
            lists.sort();
            lists.dedup();
            f.caches.push(RawCache { level, kind, size_bytes: size, shared_by, instances: (!lists.is_empty()).then_some(lists.len()) });
        }

        f.memory_bytes = text(root, "proc/meminfo").and_then(|t| meminfo_total(&t));
        let name = text(root, "etc/os-release").and_then(|t| os_release_name(&t));
        let kernel = text(root, "proc/sys/kernel/osrelease").map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        f.os_version = match (name, kernel) {
            (Some(n), Some(k)) => Some(format!("{n}, kernel {k}")),
            (n, k) => n.or(k.map(|k| format!("kernel {k}"))),
        };
        // the register of the first core, where the kernel offers it (AArch64)
        if let Some(t) = text(root, "sys/devices/system/cpu/cpu0/regs/identification/midr_el1")
            && let Ok(midr) = u64::from_str_radix(t.trim().trim_start_matches("0x"), 16)
        {
            f.midr = Some(format!("0x{midr:08x}"));
            f.vendor.get_or_insert_with(|| arm_implementer(midr));
        }
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[repr(C)]
    struct OsVersionInfoW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalProcessorInformation(buffer: *mut c_void, length: *mut u32) -> i32;
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn IsWow64Process2(process: *mut c_void, process_machine: *mut u16, native_machine: *mut u16) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }

    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xaa64;

    pub fn read(f: &mut Facts) {
        let mut len: u32 = 0;
        // SAFETY: with a null buffer and length 0 the call only writes the length it needs into `len`.
        unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len) };
        if len > 0 {
            // u64 elements: the records hold pointer-sized fields and are written aligned
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            // SAFETY: `buf` holds at least `len` bytes, aligned to 8, and `len` says so.
            if unsafe { GetLogicalProcessorInformation(buf.as_mut_ptr().cast(), &mut len) } != 0 {
                let bytes: Vec<u8> = buf.iter().flat_map(|w| w.to_le_bytes()).take(len as usize).collect();
                let (cores, caches) = glpi_records(&bytes);
                f.physical_cores = (cores > 0).then_some(cores);
                f.caches = caches;
            }
        }
        let mut mem = MemoryStatusEx { length: size_of::<MemoryStatusEx>() as u32, memory_load: 0, total_phys: 0, avail_phys: 0, total_page_file: 0, avail_page_file: 0, total_virtual: 0, avail_virtual: 0, avail_extended_virtual: 0 };
        // SAFETY: `length` is set to the size of the struct, as the call requires.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            f.memory_bytes = Some(mem.total_phys);
        }
        let mut v = OsVersionInfoW { size: size_of::<OsVersionInfoW>() as u32, major: 0, minor: 0, build: 0, platform: 0, service_pack: [0; 128] };
        // SAFETY: `size` is set to the size of the struct; the call fills it and returns 0 on success.
        if unsafe { RtlGetVersion(&mut v) } == 0 {
            f.os_version = Some(windows_name(v.major, v.minor, v.build));
        }
        let (mut process, mut native) = (0u16, 0u16);
        // SAFETY: the pseudo handle of this process is always valid; both pointers are to local values.
        if unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) } != 0
            && cfg!(target_arch = "x86_64")
            && native == IMAGE_FILE_MACHINE_ARM64
        {
            f.emulation = Some("x86-64 emulation on Arm64 (Windows)".to_string());
        }
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;

    fn sysctl(key: &str) -> Option<String> {
        let out = std::process::Command::new("sysctl").args(["-n", key]).output().ok()?;
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !v.is_empty()).then_some(v)
    }

    fn number(key: &str) -> Option<u64> {
        sysctl(key)?.parse().ok()
    }

    pub fn read(f: &mut Facts) {
        f.physical_cores = number("hw.physicalcpu").map(|n| n as usize);
        f.memory_bytes = number("hw.memsize");
        f.os_version = sysctl("kern.osproductversion").map(|v| format!("macOS {v}"));
        // the sizes of the first (on Apple silicon: performance) cores; macOS does not say how they are shared
        for (key, level, kind) in [("hw.l1dcachesize", 1, "data"), ("hw.l1icachesize", 1, "instruction"), ("hw.l2cachesize", 2, "unified"), ("hw.l3cachesize", 3, "unified")] {
            if let Some(size) = number(key).filter(|&s| s > 0) {
                f.caches.push(RawCache { level, kind, size_bytes: size, shared_by: None, instances: None });
            }
        }
        if number("sysctl.proc_translated") == Some(1) {
            f.emulation = Some("Rosetta 2 (macOS)".to_string());
        }
        if cfg!(target_arch = "aarch64") {
            f.vendor = Some("Apple".to_string());
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod os {
    pub fn read(_: &mut super::Facts) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_applies_the_extended_fields() {
        // AMD Ryzen 9 3900X: family 23 (15 + 8), model 0x71
        assert_eq!(x86_signature(0x0087_0f10), (23, 113, 0));
        // Intel Core i7-8700: family 6, model 0x9e, stepping 10
        assert_eq!(x86_signature(0x0009_06ea), (6, 158, 10));
        // a family below 6 keeps its base model
        assert_eq!(x86_signature(0x0005_0543), (5, 4, 3));
    }

    #[test]
    fn linux_texts_are_read() {
        assert_eq!(cpu_list_count("0-2,12-14\n"), Some(6));
        assert_eq!(cpu_list_count("5"), Some(1));
        assert_eq!(cpu_list_count("3-1"), None);
        assert_eq!(cpu_list_count("x"), None);
        assert_eq!(size_text("32K\n"), Some(32 << 10));
        assert_eq!(size_text("16384K"), Some(16 << 20));
        assert_eq!(size_text("1M"), Some(1 << 20));
        assert_eq!(size_text("12 Q"), None);
        assert_eq!(meminfo_total("MemTotal:       31729636 kB\nMemFree: 1 kB\n"), Some(31_729_636 * 1024));
        assert_eq!(os_release_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 26.04.1 LTS\"\n").as_deref(), Some("Ubuntu 26.04.1 LTS"));
        assert_eq!(linux_cache_kind("Unified\n"), Some("unified"));
        assert_eq!(arm_implementer(0x410f_d0c0), "Arm");
        assert_eq!(arm_implementer(0x611f_0221), "Apple");
    }

    /// The layout of `SYSTEM_LOGICAL_PROCESSOR_INFORMATION` on x86-64, built here so the parsing is tested
    /// on every system.
    fn record(mask: u64, relationship: u32, level: u8, size: u32, kind: u32) -> [u8; 32] {
        let mut r = [0u8; 32];
        r[0..8].copy_from_slice(&mask.to_le_bytes());
        r[8..12].copy_from_slice(&relationship.to_le_bytes());
        r[16] = level;
        r[20..24].copy_from_slice(&size.to_le_bytes());
        r[24..28].copy_from_slice(&kind.to_le_bytes());
        r
    }

    #[test]
    fn windows_records_give_cores_and_caches_with_their_instances() {
        let mut buf = Vec::new();
        for core in 0..4u64 {
            buf.extend(record(0b11 << (2 * core), 0, 0, 0, 0));
            buf.extend(record(0b11 << (2 * core), 2, 1, 48 << 10, 2));
            buf.extend(record(0b11 << (2 * core), 2, 1, 32 << 10, 1));
        }
        buf.extend(record(0xff, 2, 3, 12 << 20, 0));
        buf.extend(record(0xff, 3, 0, 0, 0)); // a package: not a core
        buf.extend(record(0xff, 2, 1, 1 << 10, 3)); // a trace cache: left out
        let (cores, caches) = glpi_records(&buf);
        assert_eq!(cores, 4);
        let c = |level, kind, size_bytes, shared_by, instances| RawCache { level, kind, size_bytes, shared_by: Some(shared_by), instances: Some(instances) };
        assert_eq!(caches, vec![c(1, "data", 48 << 10, 2, 4), c(1, "instruction", 32 << 10, 2, 4), c(3, "unified", 12 << 20, 8, 1)]);
        assert_eq!(windows_name(10, 0, 26100), "Windows 11 (10.0.26100)");
        assert_eq!(windows_name(10, 0, 19045), "Windows 10 (10.0.19045)");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_tree_gives_cores_caches_memory_system_and_midr() {
        let root = std::env::temp_dir().join(format!("otfft-bench-sysfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |path: &str, text: &str| {
            let p = root.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        // two cores with two threads each; L1d per core, L2 shared by all four
        for (cpu, core) in [(0, 0), (1, 1), (2, 0), (3, 1)] {
            let d = format!("sys/devices/system/cpu/cpu{cpu}");
            put(&format!("{d}/topology/physical_package_id"), "0\n");
            put(&format!("{d}/topology/core_id"), &format!("{core}\n"));
            put(&format!("{d}/cache/index0/level"), "1\n");
            put(&format!("{d}/cache/index0/type"), "Data\n");
            put(&format!("{d}/cache/index0/size"), "32K\n");
            put(&format!("{d}/cache/index0/shared_cpu_list"), if core == 0 { "0,2\n" } else { "1,3\n" });
            put(&format!("{d}/cache/index1/level"), "2\n");
            put(&format!("{d}/cache/index1/type"), "Unified\n");
            put(&format!("{d}/cache/index1/size"), "2048K\n");
            put(&format!("{d}/cache/index1/shared_cpu_list"), "0-3\n");
        }
        put("sys/devices/system/cpu/cpufreq/policy0/x", "not a cpu");
        put("sys/devices/system/cpu/cpu0/regs/identification/midr_el1", "0x00000000410fd0c0\n");
        put("proc/meminfo", "MemTotal: 8000 kB\n");
        put("etc/os-release", "PRETTY_NAME=\"Test OS 1\"\n");
        put("proc/sys/kernel/osrelease", "6.1.0\n");
        let mut f = Facts::default();
        os::read_from(&root, &mut f);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(f.physical_cores, Some(2));
        assert_eq!(f.caches, vec![
            RawCache { level: 1, kind: "data", size_bytes: 32 << 10, shared_by: Some(2), instances: Some(2) },
            RawCache { level: 2, kind: "unified", size_bytes: 2 << 20, shared_by: Some(4), instances: Some(1) },
        ]);
        assert_eq!(f.memory_bytes, Some(8000 * 1024));
        assert_eq!(f.os_version.as_deref(), Some("Test OS 1, kernel 6.1.0"));
        assert_eq!(f.midr.as_deref(), Some("0x410fd0c0"));
        assert_eq!(f.vendor.as_deref(), Some("Arm"));
    }
}
