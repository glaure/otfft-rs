//! Getting the C++ OTFFT library from the release page of the C++ project (UI-21).
//!
//! Two steps, so the user can agree to what is fetched: [`plan`] reads the list of releases and the
//! `manifest.json` of one (small, no data about the machine or the user: only the file names go in
//! the requests), and [`download`] fetches the files of the plan. Every file is checked against the
//! SHA-256 and the size of the manifest before it is stored under its `install_name`; a file that
//! differs is not stored. Nothing is run here: the caller loads the library afterwards (UI-22).

use crate::cpp::ABI_VERSION;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt;
use std::path::{Path, PathBuf};

/// The release page of the C++ project.
pub const REPOSITORY: &str = "DEWETRON/otfft";
/// The manifest schema this module reads.
pub const SCHEMA: u32 = 1;

#[derive(Debug)]
pub enum FetchError {
    Network(String),
    /// The server answered with something that is not what the release page publishes.
    Format(String),
    /// No release with a manifest (that fits the choice of pre-releases).
    NoRelease { prerelease_allowed: bool },
    /// The release has no library for this system.
    NoTarget { os: String, arch: String, tag: String },
    Abi { found: i32, known: i32, tag: String },
    /// A file is not the one the manifest names.
    Mismatch { name: String, what: &'static str },
    Io(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::Network(e) => write!(f, "network: {e}"),
            FetchError::Format(e) => write!(f, "unexpected answer from the release page: {e}"),
            FetchError::NoRelease { prerelease_allowed: true } => write!(f, "the C++ project has no release with a manifest"),
            FetchError::NoRelease { prerelease_allowed: false } => {
                write!(f, "the C++ project has no release (without \"pre-release\") with a manifest; allow pre-releases to see the others")
            }
            FetchError::NoTarget { os, arch, tag } => {
                write!(f, "{tag} has no library for {os} {arch}; choose a file yourself or see DEWETRON/otfft issue 112")
            }
            FetchError::Abi { found, known, tag } => {
                write!(f, "{tag} has interface version {found}; this app knows version {known}")
            }
            FetchError::Mismatch { name, what } => write!(f, "{name}: {what} differs from the manifest, not stored"),
            FetchError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Reads a URL. The real one is [`Web`]; the tests give canned answers.
pub trait Http {
    /// The body of `url`, at most `limit` bytes (more is an error).
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>, FetchError>;
}

/// HTTPS through `ureq`. Sends the file name in the URL and a fixed `User-Agent`, nothing else.
pub struct Web;

impl Http for Web {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
        let agent: ureq::Agent =
            ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(600))).build().into();
        let mut response = agent
            .get(url)
            .header("User-Agent", "otfft-bench")
            .call()
            .map_err(|e| FetchError::Network(e.to_string()))?;
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| FetchError::Network(e.to_string()))
    }
}

#[derive(Deserialize)]
struct ReleaseEntry {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<AssetEntry>,
}

#[derive(Deserialize)]
struct AssetEntry {
    name: String,
}

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    tag: String,
    #[serde(default)]
    prerelease: bool,
    library_version: String,
    abi_version: i32,
    files: Vec<ManifestFile>,
}

#[derive(Deserialize)]
struct ManifestFile {
    name: String,
    install_name: String,
    role: String,
    os: String,
    arch: String,
    sha256: String,
    size: u64,
}

/// One file to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub install_name: String,
    /// `library`, `runtime` or `license`.
    pub role: String,
    pub sha256: String,
    pub size: u64,
    pub url: String,
}

/// What would be downloaded: shown to the user before anything is (UI-21).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub tag: String,
    pub prerelease: bool,
    pub library_version: String,
    pub files: Vec<File>,
}

impl Plan {
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    /// The file of role `library`.
    pub fn library(&self) -> &File {
        self.files.iter().find(|f| f.role == "library").expect("a plan always has its library")
    }
}

fn api_url() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=30")
}

fn download_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}")
}

/// The system as the manifest names it: `os` is `windows`, `linux` or `macos`; `arch` is `x86_64` or `aarch64`.
pub fn this_system() -> (&'static str, &'static str) {
    (std::env::consts::OS, std::env::consts::ARCH)
}

/// Chooses the newest release that has a `manifest.json` (pre-releases only if `prerelease`), reads
/// the manifest, and picks the files for `os` and `arch` by their fields, never by their names.
pub fn plan(http: &dyn Http, os: &str, arch: &str, prerelease: bool) -> Result<Plan, FetchError> {
    let list = http.get(&api_url(), 4 << 20)?;
    let releases: Vec<ReleaseEntry> = serde_json::from_slice(&list).map_err(|e| FetchError::Format(e.to_string()))?;
    let chosen = releases
        .iter()
        .find(|r| !r.draft && (prerelease || !r.prerelease) && r.assets.iter().any(|a| a.name == "manifest.json"))
        .ok_or(FetchError::NoRelease { prerelease_allowed: prerelease })?;
    let text = http.get(&download_url(&chosen.tag_name, "manifest.json"), 4 << 20)?;
    plan_from_manifest(&text, &chosen.tag_name, os, arch)
}

/// The plan for `os` and `arch` from the text of a manifest of release `tag`.
pub fn plan_from_manifest(text: &[u8], tag: &str, os: &str, arch: &str) -> Result<Plan, FetchError> {
    let m: Manifest = serde_json::from_slice(text).map_err(|e| FetchError::Format(e.to_string()))?;
    if m.schema != SCHEMA {
        return Err(FetchError::Format(format!("manifest schema {}, this app reads {SCHEMA}", m.schema)));
    }
    if m.tag != tag {
        return Err(FetchError::Format(format!("the manifest of {tag} says it is for {}", m.tag)));
    }
    if m.abi_version != ABI_VERSION {
        return Err(FetchError::Abi { found: m.abi_version, known: ABI_VERSION, tag: m.tag });
    }
    let fits = |f: &&ManifestFile| (f.os == os && f.arch == arch) || (f.os == "all" && f.arch == "all");
    let mut files = Vec::new();
    for f in m.files.iter().filter(fits).filter(|f| matches!(f.role.as_str(), "library" | "runtime" | "license")) {
        // the names go into a path and a URL: a name with a separator is not one of ours
        if [&f.install_name, &f.name].iter().any(|n| n.is_empty() || n.contains(['/', '\\']) || *n == "..") {
            return Err(FetchError::Format(format!("file name {:?} is not a plain name", f.install_name)));
        }
        files.push(File {
            name: f.name.clone(),
            install_name: f.install_name.clone(),
            role: f.role.clone(),
            sha256: f.sha256.to_lowercase(),
            size: f.size,
            url: download_url(tag, &f.name),
        });
    }
    if !files.iter().any(|f| f.role == "library") {
        return Err(FetchError::NoTarget { os: os.to_string(), arch: arch.to_string(), tag: tag.to_string() });
    }
    Ok(Plan { tag: m.tag, prerelease: m.prerelease, library_version: m.library_version, files })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Whether `bytes` is the file the manifest describes.
fn check(file: &File, bytes: &[u8]) -> Result<(), FetchError> {
    if bytes.len() as u64 != file.size {
        return Err(FetchError::Mismatch { name: file.name.clone(), what: "the size" });
    }
    if sha256(bytes) != file.sha256 {
        return Err(FetchError::Mismatch { name: file.name.clone(), what: "the SHA-256" });
    }
    Ok(())
}

/// The folder where the app keeps its downloads: `%LOCALAPPDATA%\otfft-bench`,
/// `~/Library/Application Support/otfft-bench` or `$XDG_DATA_HOME/otfft-bench` (`~/.local/share`).
pub fn data_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))?
    };
    Some(base.join("otfft-bench"))
}

/// The libraries downloaded into `dir/cpp/<tag>/`, newest release first (D132): `v11.6.0` before
/// `v11.6.0-rc4` before `v11.6.0-rc3` before `v11.5.0`; a folder whose name is no version comes last,
/// one without the library of this system is left out. The app loads the first that loads at start.
pub fn downloaded(dir: &Path) -> Vec<PathBuf> {
    let name = format!("{}otfft_c{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let Ok(entries) = std::fs::read_dir(dir.join("cpp")) else { return Vec::new() };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path().join(&name);
            path.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), path))
        })
        .collect();
    found.sort_by(|a, b| tag_key(&b.0).cmp(&tag_key(&a.0)).then_with(|| a.0.cmp(&b.0)));
    found.into_iter().map(|(_, p)| p).collect()
}

/// The order of a release tag such as `v11.6.0-rc4`: `None` for a name that is no version (it sorts
/// first, so last when the order is turned round), then the numbers, then a release before its
/// pre-releases, then the number of the pre-release.
fn tag_key(tag: &str) -> Option<(Vec<u64>, bool, u64)> {
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let (numbers, pre) = match tag.split_once('-') {
        Some((n, p)) => (n, Some(p)),
        None => (tag, None),
    };
    let numbers = numbers.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u64>>>()?;
    let pre_number = match pre {
        None => 0,
        Some(p) => p.trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '.').parse().unwrap_or(0),
    };
    Some((numbers, pre.is_none(), pre_number))
}

/// Fetches every file of `plan` into `dir/cpp/<tag>/` and returns the path of the library. A file that
/// is already there and matches is not fetched again; a file that does not match is not stored. The
/// bytes are checked in memory and written to a temporary name first, so a stored file is a checked one.
/// `progress` gets the number of files done and the name of the one that is next.
pub fn download(
    http: &dyn Http,
    plan: &Plan,
    dir: &Path,
    progress: &mut dyn FnMut(usize, &str),
) -> Result<PathBuf, FetchError> {
    let target = dir.join("cpp").join(&plan.tag);
    std::fs::create_dir_all(&target).map_err(|e| FetchError::Io(format!("{}: {e}", target.display())))?;
    for (i, file) in plan.files.iter().enumerate() {
        progress(i, &file.name);
        let path = target.join(&file.install_name);
        if std::fs::read(&path).is_ok_and(|have| check(file, &have).is_ok()) {
            continue;
        }
        let bytes = http.get(&file.url, file.size)?;
        check(file, &bytes)?;
        let part = target.join(format!("{}.part", file.install_name));
        std::fs::write(&part, &bytes).map_err(|e| FetchError::Io(format!("{}: {e}", part.display())))?;
        std::fs::rename(&part, &path).map_err(|e| FetchError::Io(format!("{}: {e}", path.display())))?;
    }
    progress(plan.files.len(), "");
    Ok(target.join(&plan.library().install_name))
}
