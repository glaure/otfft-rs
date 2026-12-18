//! The machine summary of a profile (UI-9). Nothing that identifies a person or a machine
//! (UI-11): no user name, host name, address or serial number.

use serde::{Deserialize, Serialize};

mod sys;

/// One kind of cache of the CPU (UI-9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cache {
    pub level: u8,
    /// `data`, `instruction` or `unified`.
    pub kind: String,
    pub size_bytes: u64,
    /// How many logical CPUs share one of them, where the system says.
    #[serde(default)]
    pub shared_by: Option<usize>,
    /// How many of them the machine has, where the system says.
    #[serde(default)]
    pub instances: Option<usize>,
}

/// The machine a profile was made on. The keys after `available_isas` were added later in version 1
/// (UI-10): a file without them reads with `None` and no caches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineInfo {
    pub os: String,
    pub arch: String,
    pub cpu_brand: String,
    pub logical_cpus: usize,
    /// Instruction-set flags that matter to otfft-rs, including AVX-512 subsets (D71).
    pub features: Vec<String>,
    /// `Isa::detect()` of the library.
    pub detected_isa: String,
    /// Every `Isa` that `Isa::is_available` accepts on this CPU.
    pub available_isas: Vec<String>,
    /// `GenuineIntel`, `AuthenticAMD` (CPUID), or the designer of an Arm core.
    #[serde(default)]
    pub cpu_vendor: Option<String>,
    /// Family, model and stepping from CPUID (x86-64).
    #[serde(default)]
    pub cpu_family: Option<u32>,
    #[serde(default)]
    pub cpu_model: Option<u32>,
    #[serde(default)]
    pub cpu_stepping: Option<u32>,
    /// `MIDR_EL1` of the first core (AArch64 on Linux).
    #[serde(default)]
    pub midr: Option<String>,
    #[serde(default)]
    pub physical_cores: Option<usize>,
    #[serde(default)]
    pub caches: Vec<Cache>,
    #[serde(default)]
    pub memory_bytes: Option<u64>,
    /// The name and version of the system, such as `Ubuntu 26.04.1 LTS, kernel 7.0.0` or `Windows 11 (10.0.26100)`.
    #[serde(default)]
    pub os_version: Option<String>,
    /// Set when the program does not run on the CPU itself (Rosetta, x86-64 emulation on Arm): the numbers
    /// are those of the emulation. Such a profile is marked, not refused.
    #[serde(default)]
    pub emulation: Option<String>,
}

/// A size in binary units: `32 KiB`, `16 MiB`, `30.3 GiB`.
pub fn binary_size(bytes: u64) -> String {
    let (v, unit) = match bytes {
        b if b >= 1 << 30 => (b as f64 / (1u64 << 30) as f64, "GiB"),
        b if b >= 1 << 20 => (b as f64 / (1u64 << 20) as f64, "MiB"),
        b if b >= 1 << 10 => (b as f64 / (1u64 << 10) as f64, "KiB"),
        b => (b as f64, "B"),
    };
    if v.fract() == 0.0 { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") }
}

#[cfg(target_arch = "x86_64")]
macro_rules! x86_flags {
    ($($f:tt),* $(,)?) => {{
        let mut v: Vec<String> = Vec::new();
        $( if std::arch::is_x86_feature_detected!($f) { v.push($f.to_string()); } )*
        v
    }};
}

fn features() -> Vec<String> {
    #[cfg(target_arch = "x86_64")]
    {
        x86_flags!(
            "sse2", "sse4.1", "sse4.2", "avx", "avx2", "fma", "avx512f", "avx512dq", "avx512bw", "avx512vl",
            "avx512cd", "avx512vnni"
        )
    }
    #[cfg(target_arch = "aarch64")]
    {
        let mut v = Vec::new();
        if std::arch::is_aarch64_feature_detected!("neon") {
            v.push("neon".to_string());
        }
        v
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        Vec::new()
    }
}

/// The brand string from the CPUID leaves 0x80000002 to 0x80000004.
#[cfg(target_arch = "x86_64")]
fn cpu_brand() -> Option<String> {
    use std::arch::x86_64::__cpuid;
    // CPUID is part of the x86-64 baseline; the leaf 0x80000000 tells whether the brand leaves exist.
    let max = __cpuid(0x8000_0000).eax;
    if max < 0x8000_0004 {
        return None;
    }
    let mut bytes = Vec::with_capacity(48);
    for leaf in 0x8000_0002u32..=0x8000_0004 {
        let r = __cpuid(leaf);
        for reg in [r.eax, r.ebx, r.ecx, r.edx] {
            bytes.extend_from_slice(&reg.to_le_bytes());
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    Some(clean_brand(text.trim_matches(|c: char| c == '\0' || c.is_whitespace())))
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_brand() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        for key in ["model name", "Model", "Hardware"] {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim() == key
                {
                    return Some(clean_brand(v));
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("sysctl").args(["-n", "machdep.cpu.brand_string"]).output().ok()?;
        out.status.success().then(|| clean_brand(&String::from_utf8_lossy(&out.stdout)))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Collapses runs of blanks in a brand string ("Intel(R) Core(TM)   i7" to "Intel(R) Core(TM) i7").
pub fn clean_brand(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl MachineInfo {
    pub fn detect() -> Self {
        let isa_name = otfft_rs::isa_name;
        let f = sys::facts();
        MachineInfo {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_brand: cpu_brand().filter(|b| !b.is_empty()).unwrap_or_else(|| "unknown".to_string()),
            logical_cpus: std::thread::available_parallelism().map_or(1, |n| n.get()),
            features: features(),
            detected_isa: isa_name(otfft_rs::Isa::detect()).to_string(),
            available_isas: otfft_rs::Isa::ALL
                .iter()
                .filter(|i| i.is_available())
                .map(|&i| isa_name(i).to_string())
                .collect(),
            cpu_vendor: f.vendor.clone(),
            cpu_family: f.signature.map(|s| s.0),
            cpu_model: f.signature.map(|s| s.1),
            cpu_stepping: f.signature.map(|s| s.2),
            midr: f.midr.clone(),
            physical_cores: f.physical_cores,
            caches: f
                .caches
                .iter()
                .map(|c| Cache {
                    level: c.level,
                    kind: c.kind.to_string(),
                    size_bytes: c.size_bytes,
                    shared_by: c.shared_by,
                    instances: c.instances,
                })
                .collect(),
            memory_bytes: f.memory_bytes,
            os_version: f.os_version.clone(),
            emulation: f.emulation.clone(),
        }
    }

    /// The summary as label and text, for the command line and the window; a fact that is missing is left out.
    pub fn details(&self) -> Vec<(&'static str, String)> {
        let mut v = vec![("CPU", self.cpu_brand.clone())];
        let mut id: Vec<String> = Vec::new();
        id.extend(self.cpu_vendor.clone());
        if let (Some(f), Some(m), Some(s)) = (self.cpu_family, self.cpu_model, self.cpu_stepping) {
            id.push(format!("family {f}, model {m}, stepping {s}"));
        }
        id.extend(self.midr.as_ref().map(|m| format!("MIDR {m}")));
        if !id.is_empty() {
            v.push(("Identity", id.join(", ")));
        }
        v.push((
            "Cores",
            match self.physical_cores {
                Some(p) => format!("{p} physical, {} logical", self.logical_cpus),
                None => format!("{} logical", self.logical_cpus),
            },
        ));
        if !self.caches.is_empty() {
            let caches: Vec<String> = self
                .caches
                .iter()
                .map(|c| {
                    let kind = match c.kind.as_str() {
                        "data" => "d",
                        "instruction" => "i",
                        _ => "",
                    };
                    let count = c.instances.filter(|&i| i > 1).map(|i| format!(" ×{i}")).unwrap_or_default();
                    format!("L{}{kind} {}{count}", c.level, binary_size(c.size_bytes))
                })
                .collect();
            v.push(("Caches", caches.join(", ")));
        }
        v.extend(self.memory_bytes.map(|m| ("Memory", binary_size(m))));
        v.push(("System", format!("{} ({} {})", self.os_version.as_deref().unwrap_or(&self.os), self.os, self.arch)));
        v.push(("Instruction sets", format!("{} detected; available {}", self.detected_isa, self.available_isas.join(", "))));
        v.push(("Flags", self.features.join(" ")));
        v.extend(self.emulation.clone().map(|e| ("Emulation", e)));
        v
    }
}
