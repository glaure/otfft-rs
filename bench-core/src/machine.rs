//! The machine summary of a profile (UI-9). Nothing that identifies a person or a machine
//! (UI-11): no user name, host name, address or serial number.

use serde::{Deserialize, Serialize};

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
        }
    }
}
