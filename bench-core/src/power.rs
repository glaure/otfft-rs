//! The conditions of a run that can spoil a number (UI-5, D91): the power source, the power plan or
//! governor, the CPUs the process may use, the kind of core the measuring thread is pinned to on a CPU
//! with two kinds, and thermal throttling during the run. Read from the system without new
//! dependencies; what a system does not give is `None`.

use serde::{Deserialize, Serialize};

/// Recorded in the profile's settings (`settings.power`); every key may be missing in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Power {
    /// `AC`, `battery`, or `AC (no battery)`.
    #[serde(default)]
    pub source: Option<String>,
    /// The power plan (Windows), the governor and its settings (Linux), Low Power Mode (macOS).
    #[serde(default)]
    pub plan: Option<String>,
    /// The power setting asks the CPU to save energy or not to boost, so it may run below full speed.
    #[serde(default)]
    pub saving: bool,
    /// The logical CPUs this process may run on.
    #[serde(default)]
    pub allowed_cpus: Option<usize>,
    /// `performance` or `efficiency`: the kind of core the thread was pinned to, on a CPU with both.
    #[serde(default)]
    pub core_kind: Option<String>,
    /// Thermal throttling events the system counted during the run (Linux on Intel CPUs).
    #[serde(default)]
    pub throttle_events: Option<u64>,
    /// The clock of the pinned CPU after each length, in MHz: the peak and the lowest after it of the
    /// largest fall (Linux, Windows; read only while the thread is pinned).
    #[serde(default)]
    pub clock_peak_mhz: Option<u32>,
    #[serde(default)]
    pub clock_low_mhz: Option<u32>,
    /// The system reported that it held the CPU below its full speed (Windows: a processor's clock
    /// limit below its maximum; macOS: `CPU_Speed_Limit` below 100).
    #[serde(default)]
    pub speed_limited: bool,
}

/// A fall of the clock by this share of its peak is warned about.
pub const CLOCK_FALL: f64 = 0.15;

/// The clock of the pinned CPU over a run (UI-5, D97): the largest fall from an earlier peak to a later
/// low, so that the clock rising at the start of a run is not taken for a fall.
#[derive(Clone, Debug, Default)]
pub struct ClockWatch {
    peak: u32,
    low: u32,
    best: Option<(u32, u32)>,
    limited: bool,
}

impl ClockWatch {
    /// Reads the clock of `cpu` now; call it after a length, while the thread is pinned to `cpu`.
    pub fn sample(&mut self, cpu: usize) {
        if let Some((mhz, limited)) = os::clock(cpu) {
            self.add(mhz, limited);
        }
    }

    fn add(&mut self, mhz: u32, limited: bool) {
        self.limited |= limited;
        if mhz == 0 {
            return;
        }
        if mhz > self.peak {
            self.peak = mhz;
            self.low = mhz;
        } else {
            self.low = self.low.min(mhz);
        }
        // the largest fall; with equal falls (none at all, say) the higher peak
        let key = |(peak, low): (u32, u32)| (peak - low, peak);
        if self.best.is_none_or(|b| key((self.peak, self.low)) > key(b)) {
            self.best = Some((self.peak, self.low));
        }
    }

    /// Writes what was seen into `p`, with a last look at the speed limit where the system has one.
    pub fn finish(self, p: &mut Power) {
        if let Some((peak, low)) = self.best {
            p.clock_peak_mhz = Some(peak);
            p.clock_low_mhz = Some(low);
        }
        p.speed_limited = self.limited || os::limited_now().unwrap_or(false);
    }
}

/// The logical CPUs this process may use. Call it before the thread is pinned: on Linux it counts the
/// CPUs of the calling thread.
pub fn allowed_cpus() -> Option<usize> {
    std::thread::available_parallelism().ok().map(|n| n.get())
}

/// The power source and plan, and the kind of `pinned_cpu`.
pub fn read(allowed_cpus: Option<usize>, pinned_cpu: Option<usize>) -> Power {
    let mut p = Power { allowed_cpus, ..Power::default() };
    os::read(&mut p, pinned_cpu);
    p
}

/// A counter of thermal throttling events, where the system has one: read it at the start and the end.
pub fn throttle_count() -> Option<u64> {
    os::throttle_count()
}

impl Power {
    /// The conditions as one line, for example `AC · governor schedutil · 24 of 24 CPUs · performance core`.
    pub fn summary(&self, logical_cpus: usize) -> String {
        let mut parts = Vec::new();
        parts.extend(self.source.clone());
        parts.extend(self.plan.clone());
        if let Some(a) = self.allowed_cpus {
            parts.push(format!("{a} of {logical_cpus} CPUs allowed"));
        }
        if let Some(k) = &self.core_kind {
            parts.push(format!("{k} core"));
        }
        match self.throttle_events {
            Some(0) => parts.push("not throttled".to_string()),
            Some(n) => parts.push(format!("throttled {n}×")),
            None => {}
        }
        match (self.clock_peak_mhz, self.clock_low_mhz) {
            (Some(peak), Some(low)) if low < peak => parts.push(format!("clock {peak} to {low} MHz")),
            (Some(peak), _) => parts.push(format!("clock {peak} MHz")),
            _ => {}
        }
        if self.speed_limited {
            parts.push("speed limited".to_string());
        }
        if parts.is_empty() { "not reported by this system".to_string() } else { parts.join(" · ") }
    }

    /// The conditions that make numbers lower or less steady than this machine can give, as sentences.
    pub fn warnings(&self, logical_cpus: usize) -> Vec<String> {
        let mut w = Vec::new();
        if self.source.as_deref() == Some("battery") {
            w.push("On battery power: the CPU may be held below its full speed.".to_string());
        }
        if self.saving {
            w.push(format!(
                "The power setting ({}) may hold the CPU below its full speed.",
                self.plan.as_deref().unwrap_or("energy saving")
            ));
        }
        if self.core_kind.as_deref() == Some("efficiency") {
            w.push("The measuring thread ran on an efficiency core: a performance core is faster.".to_string());
        }
        if let (Some(peak), Some(low)) = (self.clock_peak_mhz, self.clock_low_mhz)
            && f64::from(low) <= f64::from(peak) * (1.0 - CLOCK_FALL)
        {
            w.push(format!("The CPU clock fell from {peak} to {low} MHz during the run (heat or a power limit): later numbers may be lower."));
        }
        if self.speed_limited {
            w.push("The system held the CPU below its full speed during the run (a thermal or power limit).".to_string());
        }
        if let Some(n) = self.throttle_events.filter(|&n| n > 0) {
            w.push(format!("The CPU was throttled {n} time(s) during the run (too hot): later numbers may be lower."));
        }
        if let Some(a) = self.allowed_cpus.filter(|&a| a < logical_cpus) {
            w.push(format!("This process may use only {a} of the {logical_cpus} logical CPUs."));
        }
        w
    }
}

/// The CPUs of a Linux CPU list such as `0-3,8,10-11`.
#[cfg(any(target_os = "linux", test))]
fn cpu_list(s: &str) -> Vec<usize> {
    let mut v = Vec::new();
    for part in s.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) {
                    v.extend(a..=b);
                }
            }
            None => v.extend(part.parse::<usize>().ok()),
        }
    }
    v
}

/// The power source from the entries of `/sys/class/power_supply`: (type, online, status).
#[cfg(any(target_os = "linux", test))]
fn linux_source(supplies: &[(String, Option<String>, Option<String>)]) -> String {
    let batteries: Vec<_> = supplies.iter().filter(|s| s.0 == "Battery").collect();
    if batteries.is_empty() {
        return "AC (no battery)".to_string();
    }
    let mains_online = supplies.iter().any(|s| s.0 != "Battery" && s.1.as_deref() == Some("1"));
    let discharging = batteries.iter().any(|s| s.2.as_deref() == Some("Discharging"));
    if !mains_online && discharging { "battery" } else { "AC" }.to_string()
}

/// The plan from the governor, the energy preference, the platform profile and the boost switch, and
/// whether it saves energy. The governor alone is not counted: `powersave` is the normal default of the
/// Intel and AMD drivers.
#[cfg(any(target_os = "linux", test))]
fn linux_plan(governor: Option<&str>, epp: Option<&str>, profile: Option<&str>, boost: Option<&str>) -> Option<(String, bool)> {
    let mut parts = Vec::new();
    let mut saving = false;
    if let Some(g) = governor {
        parts.push(format!("governor {g}"));
    }
    if let Some(e) = epp {
        parts.push(format!("energy preference {e}"));
        saving |= e == "power";
    }
    if let Some(p) = profile {
        parts.push(format!("platform profile {p}"));
        saving |= matches!(p, "low-power" | "quiet" | "cool");
    }
    if boost == Some("0") {
        parts.push("boost off".to_string());
        saving = true;
    }
    (!parts.is_empty()).then(|| (parts.join(", "), saving))
}

/// The kind of `cpu` from the CPU lists of the two kinds (Intel: `/sys/devices/cpu_atom/cpus` and
/// `/sys/devices/cpu_core/cpus`), else from the capacity of every CPU (`cpu_capacity`, on Arm): the CPUs
/// with the largest capacity are the performance cores. `None` when the CPU has one kind.
#[cfg(any(target_os = "linux", test))]
fn linux_core_kind(atom: Option<&str>, core: Option<&str>, capacities: &[(usize, u64)], cpu: usize) -> Option<String> {
    if let (Some(atom), Some(core)) = (atom, core) {
        if cpu_list(atom).contains(&cpu) {
            return Some("efficiency".to_string());
        }
        if cpu_list(core).contains(&cpu) {
            return Some("performance".to_string());
        }
    }
    let max = capacities.iter().map(|c| c.1).max()?;
    let min = capacities.iter().map(|c| c.1).min()?;
    if max == min {
        return None;
    }
    let mine = capacities.iter().find(|c| c.0 == cpu)?.1;
    Some(if mine == max { "performance" } else { "efficiency" }.to_string())
}

/// The kind of `cpu` (in processor group 0) from the records of `GetSystemCpuSetInformation`: the
/// highest efficiency class is the performance cores. `None` when every CPU has the same class.
#[cfg(any(windows, test))]
fn windows_core_kind(buf: &[u8], cpu: usize) -> Option<String> {
    let mut classes = Vec::new();
    let mut at = 0;
    while at + 19 <= buf.len() {
        let size = u32::from_le_bytes(buf[at..at + 4].try_into().ok()?) as usize;
        let kind = u32::from_le_bytes(buf[at + 4..at + 8].try_into().ok()?);
        if size == 0 {
            break;
        }
        if kind == 0 {
            let group = u16::from_le_bytes([buf[at + 12], buf[at + 13]]);
            classes.push((group, buf[at + 14] as usize, buf[at + 18]));
        }
        at += size;
    }
    let max = classes.iter().map(|c| c.2).max()?;
    let min = classes.iter().map(|c| c.2).min()?;
    if max == min {
        return None;
    }
    let mine = classes.iter().find(|c| c.0 == 0 && c.1 == cpu)?.2;
    Some(if mine == max { "performance" } else { "efficiency" }.to_string())
}

/// The power source from `pmset -g ps`.
/// The Windows power mode (the *Power mode* slider of Settings, an overlay on the power plan) from the
/// identifier `PowerGetEffectiveOverlayScheme` gives, in lower case: its English name and whether it
/// saves energy. The identifiers are fixed, the names Settings shows are translated. *Balanced* is the
/// default and does not count as saving, as the Linux `powersave` governor does not (D91, D131).
#[cfg(any(windows, test))]
fn windows_power_mode(id: &str) -> Option<(&'static str, bool)> {
    match id {
        "00000000-0000-0000-0000-000000000000" => Some(("Balanced", false)),
        "ded574b5-45a0-4f42-8737-46345c09c238" => Some(("Best performance", false)),
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => Some(("Best power efficiency", true)),
        "3af9b8d9-7c97-431d-ad78-34a8bfea439f" => Some(("Better battery", true)),
        _ => None,
    }
}

/// Whether the power mode of Windows (D131) has any effect. It is an overlay on the *Balanced* plan: under any other
/// plan (*Ultimate Performance*, *High performance*, *Power saver*, a custom plan) Settings hides it and
/// `PowerGetEffectiveOverlayScheme` answers *Balanced* whatever was chosen, so a mode shown there would mislead
/// (D152). `None` (the plan is not known) keeps the mode.
#[cfg(any(windows, test))]
fn power_mode_applies(plan_is_balanced: Option<bool>) -> bool {
    plan_is_balanced != Some(false)
}

#[cfg(any(target_os = "macos", test))]
fn macos_source(text: &str) -> Option<String> {
    let has_battery = text.contains("InternalBattery");
    if text.contains("'Battery Power'") {
        Some("battery".to_string())
    } else if text.contains("'AC Power'") {
        Some(if has_battery { "AC" } else { "AC (no battery)" }.to_string())
    } else {
        None
    }
}

/// Whether `pmset -g therm` reports a CPU speed limit below 100 (Intel Macs; Apple Silicon has no such line).
#[cfg(any(target_os = "macos", test))]
fn macos_speed_limited(text: &str) -> Option<bool> {
    let line = text.lines().find(|l| l.trim_start().starts_with("CPU_Speed_Limit"))?;
    let value: u32 = line.split('=').nth(1)?.trim().parse().ok()?;
    Some(value < 100)
}

/// Low Power Mode from `pmset -g`: the plan and whether it saves energy.
#[cfg(any(target_os = "macos", test))]
fn macos_plan(text: &str) -> Option<(String, bool)> {
    let line = text.lines().find(|l| l.split_whitespace().next() == Some("lowpowermode"))?;
    let on = line.split_whitespace().nth(1) == Some("1");
    Some((format!("Low Power Mode {}", if on { "on" } else { "off" }), on))
}

#[cfg(target_os = "linux")]
mod os {
    use super::{Power, linux_core_kind, linux_plan, linux_source};
    use std::fs;
    use std::path::Path;

    pub fn read(p: &mut Power, pinned_cpu: Option<usize>) {
        read_from(Path::new("/"), p, pinned_cpu);
    }

    pub fn throttle_count() -> Option<u64> {
        throttle_from(Path::new("/"))
    }

    /// The clock of `cpu` in MHz: the kernel's measured average where it has one, else the current one.
    pub fn clock(cpu: usize) -> Option<(u32, bool)> {
        clock_from(Path::new("/"), cpu).map(|mhz| (mhz, false))
    }

    pub fn limited_now() -> Option<bool> {
        None
    }

    pub fn clock_from(root: &Path, cpu: usize) -> Option<u32> {
        let freq = root.join(format!("sys/devices/system/cpu/cpu{cpu}/cpufreq"));
        let khz: u64 = text(&freq.join("cpuinfo_avg_freq")).or_else(|| text(&freq.join("scaling_cur_freq")))?.parse().ok()?;
        u32::try_from(khz / 1000).ok()
    }

    fn text(path: &Path) -> Option<String> {
        fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub fn read_from(root: &Path, p: &mut Power, pinned_cpu: Option<usize>) {
        let supplies: Vec<_> = fs::read_dir(root.join("sys/class/power_supply"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let d = e.path();
                Some((text(&d.join("type"))?, text(&d.join("online")), text(&d.join("status"))))
            })
            .collect();
        p.source = Some(linux_source(&supplies));

        let cpus = root.join("sys/devices/system/cpu");
        let freq = cpus.join(format!("cpu{}/cpufreq", pinned_cpu.unwrap_or(0)));
        let boost = text(&cpus.join("cpufreq/boost")).or_else(|| text(&freq.join("boost")));
        if let Some((plan, saving)) = linux_plan(
            text(&freq.join("scaling_governor")).as_deref(),
            text(&freq.join("energy_performance_preference")).as_deref(),
            text(&root.join("sys/firmware/acpi/platform_profile")).as_deref(),
            boost.as_deref(),
        ) {
            p.plan = Some(plan);
            p.saving = saving;
        }

        if let Some(cpu) = pinned_cpu {
            let capacities: Vec<(usize, u64)> = fs::read_dir(&cpus)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_str()?.strip_prefix("cpu")?.parse().ok()?;
                    Some((n, text(&e.path().join("cpu_capacity"))?.parse().ok()?))
                })
                .collect();
            p.core_kind = linux_core_kind(
                text(&root.join("sys/devices/cpu_atom/cpus")).as_deref(),
                text(&root.join("sys/devices/cpu_core/cpus")).as_deref(),
                &capacities,
                cpu,
            );
        }
    }

    /// The sum of `core_throttle_count` over the CPUs; `None` where the kernel has no such counter.
    pub fn throttle_from(root: &Path) -> Option<u64> {
        let counts: Vec<u64> = fs::read_dir(root.join("sys/devices/system/cpu"))
            .ok()?
            .flatten()
            .filter_map(|e| text(&e.path().join("thermal_throttle/core_throttle_count"))?.parse().ok())
            .collect();
        (!counts.is_empty()).then(|| counts.iter().sum())
    }
}

#[cfg(windows)]
mod os {
    use super::{Power, power_mode_applies, windows_core_kind, windows_power_mode};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[repr(C)]
    #[derive(PartialEq, Eq, Default)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    /// The fixed identifier of the *Power saver* plan (its name is translated, its identifier is not).
    const POWER_SAVER: Guid =
        Guid { d1: 0xa184_1308, d2: 0x3541, d3: 0x4fab, d4: [0xbc, 0x81, 0xf7, 0x15, 0x56, 0xf2, 0x0b, 0x4a] };

    /// The fixed identifier of the *Balanced* plan, the only one the power mode applies to.
    const BALANCED: Guid =
        Guid { d1: 0x381b_4222, d2: 0xf694, d3: 0x41f0, d4: [0x96, 0x85, 0xff, 0x5b, 0xb2, 0x60, 0xdf, 0x2e] };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        fn GetSystemCpuSetInformation(info: *mut u8, length: u32, returned: *mut u32, process: *mut c_void, flags: u32) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    /// `PowerGetEffectiveOverlayScheme` of `powrprof.dll`: in the DLL from Windows 10 1709 but not in
    /// the SDK's import library, so it is looked up when it is needed.
    type GetOverlay = unsafe extern "system" fn(overlay: *mut Guid) -> u32;

    /// PROCESSOR_POWER_INFORMATION, one per logical processor.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ProcessorPowerInformation {
        number: u32,
        max_mhz: u32,
        current_mhz: u32,
        mhz_limit: u32,
        max_idle_state: u32,
        current_idle_state: u32,
    }

    const PROCESSOR_INFORMATION: i32 = 11;
    const ALL_PROCESSOR_GROUPS: u16 = 0xffff;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetActiveProcessorCount(group: u16) -> u32;
    }

    #[link(name = "powrprof")]
    unsafe extern "system" {
        fn CallNtPowerInformation(level: i32, input: *const c_void, input_len: u32, output: *mut c_void, output_len: u32) -> i32;
        fn PowerGetActiveScheme(user_root: *mut c_void, scheme: *mut *mut Guid) -> u32;
        fn PowerReadFriendlyName(
            root: *mut c_void,
            scheme: *const Guid,
            subgroup: *const Guid,
            setting: *const Guid,
            buffer: *mut u8,
            size: *mut u32,
        ) -> u32;
    }

    /// Whether the active plan is *Balanced*, by its identifier; `None` if Windows does not say.
    pub fn active_plan_is_balanced() -> Option<bool> {
        let mut scheme: *mut Guid = null_mut();
        // SAFETY: on success the call stores a GUID it allocated in `scheme`, which is read and then freed
        // with `LocalFree`, as its documentation says.
        unsafe {
            if PowerGetActiveScheme(null_mut(), &mut scheme) != 0 || scheme.is_null() {
                return None;
            }
            let balanced = *scheme == BALANCED;
            LocalFree(scheme.cast());
            Some(balanced)
        }
    }

    pub fn read(p: &mut Power, pinned_cpu: Option<usize>) {
        let mut s = SystemPowerStatus::default();
        // SAFETY: `s` is a `repr(C)` SYSTEM_POWER_STATUS that the call fills; it keeps no pointer to it.
        let battery_saver = if unsafe { GetSystemPowerStatus(&mut s) } != 0 {
            p.source = match s.ac_line_status {
                0 => Some("battery".to_string()),
                1 if s.battery_flag & 128 != 0 => Some("AC (no battery)".to_string()),
                1 => Some("AC".to_string()),
                _ => None,
            };
            s.system_status_flag & 1 != 0
        } else {
            false
        };

        let mut scheme: *mut Guid = null_mut();
        // SAFETY: on success the call stores a GUID it allocated in `scheme`, which is read here and then
        // freed with `LocalFree`, as its documentation says. The name is read in two calls: the first
        // with no buffer gives the size in bytes, the second fills a buffer of that size.
        unsafe {
            if PowerGetActiveScheme(null_mut(), &mut scheme) == 0 && !scheme.is_null() {
                let mut size = 0u32;
                let mut name = None;
                if PowerReadFriendlyName(null_mut(), scheme, null(), null(), null_mut(), &mut size) == 0 && size > 0 {
                    let mut buf = vec![0u8; size as usize];
                    if PowerReadFriendlyName(null_mut(), scheme, null(), null(), buf.as_mut_ptr(), &mut size) == 0 {
                        let units: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).take_while(|&u| u != 0).collect();
                        name = Some(String::from_utf16_lossy(&units));
                    }
                }
                let saver = *scheme == POWER_SAVER;
                LocalFree(scheme.cast());
                let mut plan = format!("power plan {}", name.unwrap_or_else(|| "(no name)".to_string()));
                if battery_saver {
                    plan.push_str(", battery saver on");
                }
                p.plan = Some(plan);
                p.saving = saver || battery_saver;
            } else if battery_saver {
                p.plan = Some("battery saver on".to_string());
                p.saving = true;
            }
        }

        // The power mode is an overlay on the plan; Settings changes it, not the plan (D131).
        let mut overlay = Guid::default();
        let module: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
        // SAFETY: `powrprof.dll` is loaded, as this crate links it, and stays loaded for the process, so
        // the handle needs no release. A non-null address of that name is a function of the signature
        // `GetOverlay` (`HRESULT/DWORD (GUID*)`, as Settings' own code calls it); it fills the `repr(C)`
        // GUID it is given and keeps no pointer to it.
        let filled = unsafe {
            let handle = GetModuleHandleW(module.as_ptr());
            let f = if handle.is_null() { null_mut() } else { GetProcAddress(handle, c"PowerGetEffectiveOverlayScheme".as_ptr().cast()) };
            !f.is_null() && std::mem::transmute::<*mut c_void, GetOverlay>(f)(&mut overlay) == 0
        };
        if filled && power_mode_applies(active_plan_is_balanced()) {
            let id = format!(
                "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{}",
                overlay.d1,
                overlay.d2,
                overlay.d3,
                overlay.d4[0],
                overlay.d4[1],
                overlay.d4[2..].iter().map(|b| format!("{b:02x}")).collect::<String>()
            );
            let (name, saving) = windows_power_mode(&id).map_or((id.clone(), false), |(n, s)| (n.to_string(), s));
            let mode = format!("power mode {name}");
            p.plan = Some(match p.plan.take() {
                Some(plan) => format!("{plan}, {mode}"),
                None => mode,
            });
            p.saving |= saving;
        }

        if let Some(cpu) = pinned_cpu {
            let mut length = 0u32;
            // SAFETY: the first call has no buffer and only stores the length needed. The second gets a
            // buffer of `u64` (aligned for the records) of at least that many bytes and its true length.
            unsafe {
                GetSystemCpuSetInformation(null_mut(), 0, &mut length, null_mut(), 0);
                if length > 0 {
                    let mut buf = vec![0u64; (length as usize).div_ceil(8)];
                    if GetSystemCpuSetInformation(buf.as_mut_ptr().cast(), length, &mut length, null_mut(), 0) != 0 {
                        let bytes: Vec<u8> = buf.iter().flat_map(|w| w.to_le_bytes()).take(length as usize).collect();
                        p.core_kind = windows_core_kind(&bytes, cpu);
                    }
                }
            }
        }
    }

    pub fn throttle_count() -> Option<u64> {
        None
    }

    /// The current clock of `cpu` (processor group 0) and whether its limit is below its maximum.
    pub fn clock(cpu: usize) -> Option<(u32, bool)> {
        // SAFETY: the count takes a plain number. The buffer holds one `repr(C)`
        // PROCESSOR_POWER_INFORMATION per active processor, and its length in bytes is passed, so the
        // call writes inside it; no pointer is kept after the call.
        unsafe {
            let n = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) as usize;
            if n == 0 {
                return None;
            }
            let mut info = vec![ProcessorPowerInformation::default(); n];
            let len = (n * size_of::<ProcessorPowerInformation>()) as u32;
            if CallNtPowerInformation(PROCESSOR_INFORMATION, null(), 0, info.as_mut_ptr().cast(), len) != 0 {
                return None;
            }
            let p = info.iter().find(|p| p.number as usize == cpu)?;
            Some((p.current_mhz, p.mhz_limit > 0 && p.mhz_limit < p.max_mhz))
        }
    }

    pub fn limited_now() -> Option<bool> {
        None
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::{Power, macos_plan, macos_source, macos_speed_limited};

    fn pmset(args: &[&str]) -> Option<String> {
        let out = std::process::Command::new("pmset").args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// macOS does not pin the thread (D76), so there is no one CPU to read the clock of.
    pub fn clock(_cpu: usize) -> Option<(u32, bool)> {
        None
    }

    pub fn limited_now() -> Option<bool> {
        pmset(&["-g", "therm"]).and_then(|t| macos_speed_limited(&t))
    }

    pub fn read(p: &mut Power, _pinned_cpu: Option<usize>) {
        p.source = pmset(&["-g", "ps"]).and_then(|t| macos_source(&t));
        if let Some((plan, saving)) = pmset(&["-g"]).and_then(|t| macos_plan(&t)) {
            p.plan = Some(plan);
            p.saving = saving;
        }
    }

    pub fn throttle_count() -> Option<u64> {
        None
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod os {
    pub fn read(_: &mut super::Power, _: Option<usize>) {}
    pub fn throttle_count() -> Option<u64> {
        None
    }
    pub fn clock(_: usize) -> Option<(u32, bool)> {
        None
    }
    pub fn limited_now() -> Option<bool> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_power_mode_is_named_by_its_identifier() {
        assert_eq!(windows_power_mode("00000000-0000-0000-0000-000000000000"), Some(("Balanced", false)));
        assert_eq!(windows_power_mode("ded574b5-45a0-4f42-8737-46345c09c238"), Some(("Best performance", false)));
        assert_eq!(windows_power_mode("961cc777-2547-4f9d-8174-7d86181b8a7a"), Some(("Best power efficiency", true)));
        assert_eq!(windows_power_mode("3af9b8d9-7c97-431d-ad78-34a8bfea439f"), Some(("Better battery", true)));
        assert_eq!(windows_power_mode("12345678-0000-0000-0000-000000000000"), None);
    }

    #[test]
    fn the_power_mode_is_shown_only_where_it_applies() {
        assert!(power_mode_applies(Some(true)), "under the Balanced plan");
        assert!(!power_mode_applies(Some(false)), "under Ultimate Performance, High performance, Power saver, a custom plan");
        assert!(power_mode_applies(None), "an unknown plan keeps what Windows says");
    }

    #[cfg(windows)]
    #[test]
    fn windows_reports_the_plan_and_the_mode_only_under_the_balanced_plan() {
        let p = read(None, None);
        let plan = p.plan.expect("Windows reports a plan");
        assert!(plan.starts_with("power plan "), "{plan}");
        // the mode is there under the Balanced plan and left out under any other: the test machine may have either
        let applies = power_mode_applies(os::active_plan_is_balanced());
        assert_eq!(plan.contains("power mode "), applies, "{plan}");
    }

    #[test]
    fn cpu_lists_are_read() {
        assert_eq!(cpu_list("0-3,8,10-11\n"), [0, 1, 2, 3, 8, 10, 11]);
        assert_eq!(cpu_list(""), Vec::<usize>::new());
    }

    #[test]
    fn the_linux_power_source_is_ac_unless_a_battery_discharges_without_mains() {
        let s = |t: &str, online: Option<&str>, status: Option<&str>| (t.to_string(), online.map(Into::into), status.map(Into::into));
        assert_eq!(linux_source(&[]), "AC (no battery)");
        assert_eq!(linux_source(&[s("Mains", Some("1"), None), s("Battery", None, Some("Charging"))]), "AC");
        assert_eq!(linux_source(&[s("Mains", Some("0"), None), s("Battery", None, Some("Discharging"))]), "battery");
        assert_eq!(linux_source(&[s("Battery", None, Some("Full"))]), "AC");
    }

    #[test]
    fn the_linux_plan_saves_energy_only_by_preference_profile_or_boost() {
        assert_eq!(linux_plan(Some("powersave"), None, None, Some("1")), Some(("governor powersave".into(), false)));
        assert_eq!(linux_plan(Some("schedutil"), Some("power"), None, None), Some(("governor schedutil, energy preference power".into(), true)));
        assert_eq!(linux_plan(None, None, Some("low-power"), None), Some(("platform profile low-power".into(), true)));
        assert_eq!(linux_plan(Some("performance"), None, None, Some("0")), Some(("governor performance, boost off".into(), true)));
        assert_eq!(linux_plan(None, None, None, None), None);
    }

    #[test]
    fn the_core_kind_is_known_only_on_a_cpu_with_two_kinds() {
        assert_eq!(linux_core_kind(Some("16-23"), Some("0-15"), &[], 3).as_deref(), Some("performance"));
        assert_eq!(linux_core_kind(Some("16-23"), Some("0-15"), &[], 17).as_deref(), Some("efficiency"));
        let big_little = [(0, 446), (1, 446), (2, 1024), (3, 1024)];
        assert_eq!(linux_core_kind(None, None, &big_little, 2).as_deref(), Some("performance"));
        assert_eq!(linux_core_kind(None, None, &big_little, 0).as_deref(), Some("efficiency"));
        assert_eq!(linux_core_kind(None, None, &[(0, 1024), (1, 1024)], 0), None);

        // two records of GetSystemCpuSetInformation, 32 bytes each: CPU 0 class 1, CPU 1 class 0
        let record = |cpu: u8, class: u8| {
            let mut r = vec![0u8; 32];
            r[0] = 32;
            r[14] = cpu;
            r[18] = class;
            r
        };
        let buf = [record(0, 1), record(1, 0)].concat();
        assert_eq!(windows_core_kind(&buf, 0).as_deref(), Some("performance"));
        assert_eq!(windows_core_kind(&buf, 1).as_deref(), Some("efficiency"));
        assert_eq!(windows_core_kind(&[record(0, 0), record(1, 0)].concat(), 0), None);
    }

    #[test]
    fn macos_pmset_texts_are_read() {
        assert_eq!(macos_source("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged;").as_deref(), Some("AC"));
        assert_eq!(macos_source("Now drawing from 'Battery Power'\n -InternalBattery-0").as_deref(), Some("battery"));
        assert_eq!(macos_source("Now drawing from 'AC Power'\n").as_deref(), Some("AC (no battery)"));
        assert_eq!(macos_plan("System-wide power settings:\n lowpowermode         1\n"), Some(("Low Power Mode on".into(), true)));
        assert_eq!(macos_plan(" lowpowermode 0\n"), Some(("Low Power Mode off".into(), false)));
    }

    #[test]
    fn the_clock_watch_finds_the_largest_fall_after_a_peak_not_the_ramp_up() {
        let watch = |samples: &[u32]| {
            let mut w = ClockWatch::default();
            for &s in samples {
                w.add(s, false);
            }
            let mut p = Power::default();
            w.finish(&mut p);
            (p.clock_peak_mhz, p.clock_low_mhz)
        };
        assert_eq!(watch(&[2200, 3800, 4200, 4200]), (Some(4200), Some(4200)), "rising at the start is no fall");
        assert_eq!(watch(&[2200, 4200, 4100, 3500, 3900]), (Some(4200), Some(3500)));
        assert_eq!(watch(&[4000, 3900, 4300, 3400]), (Some(4300), Some(3400)), "the larger fall after the second peak");
        assert_eq!(watch(&[4300, 3400, 4400, 4300]), (Some(4300), Some(3400)), "a later, smaller fall does not hide it");
        assert_eq!(watch(&[]), (None, None));
        let mut w = ClockWatch::default();
        w.add(3000, true);
        let mut p = Power::default();
        w.finish(&mut p);
        assert!(p.speed_limited);
    }

    #[test]
    fn macos_speed_limit_is_read_from_pmset_therm() {
        assert_eq!(macos_speed_limited("CPU_Scheduler_Limit \t= 100\nCPU_Available_CPUs \t= 8\nCPU_Speed_Limit \t= 80\n"), Some(true));
        assert_eq!(macos_speed_limited("CPU_Speed_Limit \t= 100\n"), Some(false));
        assert_eq!(macos_speed_limited("Note: No thermal warning level has been recorded\n"), None);
    }

    #[test]
    fn warnings_name_what_holds_the_cpu_back() {
        let p = Power {
            source: Some("battery".into()),
            plan: Some("power plan Power saver".into()),
            saving: true,
            allowed_cpus: Some(4),
            core_kind: Some("efficiency".into()),
            throttle_events: Some(3),
            clock_peak_mhz: Some(4200),
            clock_low_mhz: Some(3400),
            speed_limited: true,
        };
        let w = p.warnings(8);
        assert_eq!(w.len(), 7, "{w:?}");
        assert!(w[1].contains("Power saver"));
        assert_eq!(
            p.summary(8),
            "battery · power plan Power saver · 4 of 8 CPUs allowed · efficiency core · throttled 3× · clock 4200 to 3400 MHz · speed limited"
        );
        let small_fall = Power { clock_peak_mhz: Some(4200), clock_low_mhz: Some(3800), ..Power::default() };
        assert!(small_fall.warnings(8).is_empty(), "a 10% fall is not warned about");
        let fine = Power { source: Some("AC".into()), allowed_cpus: Some(8), throttle_events: Some(0), ..Power::default() };
        assert!(fine.warnings(8).is_empty());
        assert_eq!(Power::default().summary(8), "not reported by this system");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_tree_gives_source_plan_kind_and_throttling() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("otfft-power-{}", std::process::id()));
        let w = |p: &str, t: &str| {
            let f = root.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, t).unwrap();
        };
        w("sys/class/power_supply/AC/type", "Mains\n");
        w("sys/class/power_supply/AC/online", "0\n");
        w("sys/class/power_supply/BAT0/type", "Battery\n");
        w("sys/class/power_supply/BAT0/status", "Discharging\n");
        w("sys/devices/system/cpu/cpu1/cpufreq/scaling_governor", "powersave\n");
        w("sys/devices/system/cpu/cpu1/cpufreq/energy_performance_preference", "power\n");
        w("sys/devices/system/cpu/cpu0/cpu_capacity", "1024\n");
        w("sys/devices/system/cpu/cpu1/cpu_capacity", "512\n");
        w("sys/devices/system/cpu/cpu0/thermal_throttle/core_throttle_count", "2\n");
        w("sys/devices/system/cpu/cpu1/thermal_throttle/core_throttle_count", "5\n");
        let mut p = Power::default();
        os::read_from(&root, &mut p, Some(1));
        assert_eq!(p.source.as_deref(), Some("battery"));
        assert_eq!(p.plan.as_deref(), Some("governor powersave, energy preference power"));
        assert!(p.saving);
        assert_eq!(p.core_kind.as_deref(), Some("efficiency"));
        assert_eq!(os::throttle_from(&root), Some(7));
        w("sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq", "3600000\n");
        assert_eq!(os::clock_from(&root, 1), Some(3600), "the current clock where there is no average");
        w("sys/devices/system/cpu/cpu1/cpufreq/cpuinfo_avg_freq", "3205466\n");
        assert_eq!(os::clock_from(&root, 1), Some(3205), "the measured average first");
        fs::remove_dir_all(&root).unwrap();
    }
}
