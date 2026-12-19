//! The profile file (UI-10, UI-11): JSON, `"format": "otfft-profile"`, `"version": 1`. A reader ignores
//! keys it does not know; another version is refused with the version named.

use crate::machine::MachineInfo;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "otfft-profile";
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Software {
    pub app_version: String,
    pub otfft_rs_version: String,
    pub git_commit: String,
    pub rustc: String,
    pub target: String,
}

impl Software {
    pub fn current() -> Self {
        Software {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            otfft_rs_version: "0.0.1".to_string(),
            git_commit: env!("OTFFT_BENCH_COMMIT").to_string(),
            rustc: env!("OTFFT_BENCH_RUSTC").to_string(),
            target: env!("OTFFT_BENCH_TARGET").to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub preset: String,
    pub kinds: Vec<String>,
    pub lengths: Vec<usize>,
    /// The measuring thread was asked to pin itself and raise its priority (D76).
    #[serde(default)]
    pub pin_and_raise: bool,
    /// The logical CPU the thread was pinned to, if it was; its kind on a hybrid CPU is `power.core_kind`.
    #[serde(default)]
    pub pinned_cpu: Option<usize>,
    #[serde(default)]
    pub priority_raised: bool,
    /// Power source and plan, allowed CPUs, core kind and throttling of the run (UI-5, D91).
    #[serde(default)]
    pub power: crate::power::Power,
    /// The backend the C++ OTFFT's plans were asked for (`auto`, `avx2`, `avx512`, ...; D126), when the run
    /// had the library. Each C++ row's `isa` is the backend the plan really used.
    #[serde(default)]
    pub cpp_backend: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    /// `complex` or `real`.
    pub kind: String,
    pub length: usize,
    pub library: String,
    /// The instruction set and class where the library has them (otfft-rs).
    pub isa: Option<String>,
    pub class: Option<String>,
    pub threads: usize,
    /// The samples in ns per run, sorted; empty when the result was wrong (UI-3).
    pub samples_ns: Vec<f64>,
    pub median_ns: Option<f64>,
    /// False when the result differed from the reference by more than `1e-9` (UI-3).
    pub correct: bool,
    /// The samples, without the smallest and the largest, differ by more than 10% of the median (UI-5, D76).
    pub noisy: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub format: String,
    pub version: u32,
    pub machine: MachineInfo,
    pub software: Software,
    pub settings: Settings,
    pub libraries: Vec<Library>,
    pub measurements: Vec<Measurement>,
}

#[derive(Debug, PartialEq)]
pub enum ProfileError {
    /// Not JSON, or a field is missing or has the wrong type.
    Invalid(String),
    /// `format` is not `otfft-profile`.
    WrongFormat(String),
    /// `version` is not 1.
    WrongVersion(u64),
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileError::Invalid(m) => write!(f, "not a profile: {m}"),
            ProfileError::WrongFormat(s) => write!(f, "format is {s:?}, not {FORMAT:?}"),
            ProfileError::WrongVersion(v) => write!(f, "profile version {v} is not supported (this reader: {VERSION})"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl Profile {
    pub fn new(
        machine: MachineInfo,
        settings: Settings,
        libraries: Vec<Library>,
        measurements: Vec<Measurement>,
    ) -> Self {
        Profile {
            format: FORMAT.to_string(),
            version: VERSION,
            machine,
            software: Software::current(),
            settings,
            libraries,
            measurements,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a profile is always serialisable") + "\n"
    }

    pub fn from_json(text: &str) -> Result<Profile, ProfileError> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| ProfileError::Invalid(e.to_string()))?;
        match value.get("format").and_then(|f| f.as_str()) {
            Some(FORMAT) => {}
            other => return Err(ProfileError::WrongFormat(other.unwrap_or("missing").to_string())),
        }
        match value.get("version").and_then(|v| v.as_u64()) {
            Some(v) if v == VERSION as u64 => {}
            Some(v) => return Err(ProfileError::WrongVersion(v)),
            None => return Err(ProfileError::Invalid("version is missing".to_string())),
        }
        serde_json::from_value(value).map_err(|e| ProfileError::Invalid(e.to_string()))
    }
}
