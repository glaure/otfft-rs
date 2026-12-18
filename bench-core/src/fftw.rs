//! FFTW 3, loaded at run time and never shipped (D67, UI-23). It is GPL; the app does not contain,
//! mirror or link it. It uses a copy that is on the system, one the user points to, or (Windows
//! x86-64 only) the official 64-bit DLL archive of fftw.org, which the app downloads on the user's
//! request into its own data folder after checking a pinned SHA-256.
//!
//! The functions used are the six of `benches/support/fftw.rs`, called through pointers found in the
//! loaded library; as there, planning is `FFTW_MEASURE` with no time limit, out of place, one thread unless
//! a thread count is asked for (UI-4).

use crate::fetch::{FetchError, Http};
use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// FFTW's planner (making and destroying plans) is not thread-safe; `fftw_execute` is.
static PLANNER: Mutex<()> = Mutex::new(());

const FFTW_FORWARD: c_int = -1;
const FFTW_MEASURE: c_uint = 0;

#[derive(Debug)]
pub enum FftwError {
    Load(String),
    Symbol(String),
    Plan(usize),
}

impl fmt::Display for FftwError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FftwError::Load(e) => write!(f, "cannot load FFTW: {e}"),
            FftwError::Symbol(s) => write!(f, "not an FFTW 3 library (double precision): function {s} not found"),
            FftwError::Plan(n) => write!(f, "FFTW could not plan length {n}"),
        }
    }
}

impl std::error::Error for FftwError {}

type Plan = *mut c_void;

/// `fftw_plan_with_nthreads`, from an FFTW that has its threads and has had `fftw_init_threads` called.
type WithThreads = unsafe extern "C" fn(c_int);

/// Where the threads functions may be: in the library itself (the Windows DLL), else in the library that
/// FFTW builds next to it, `libfftw3_threads` with the same suffix and in the same folder.
fn threads_candidates(path: &Path) -> Vec<PathBuf> {
    let mut v = vec![path.to_path_buf()];
    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && let Some(rest) = name.strip_prefix("libfftw3.") {
            v.push(path.with_file_name(format!("libfftw3_threads.{rest}")));
        }
    v
}

/// The threads functions of the FFTW at `path`, ready to use; `None` if it has none.
fn load_threads(path: &Path) -> Option<WithThreads> {
    for candidate in threads_candidates(path) {
        // SAFETY: as in `Fftw::load`: the user's FFTW, or the library that belongs to it.
        let Ok(lib) = (unsafe { Library::new(&candidate) }) else { continue };
        // SAFETY: the types are the ones `fftw3.h` declares for these names.
        let found = unsafe {
            let init = lib.get::<unsafe extern "C" fn() -> c_int>(b"fftw_init_threads\0");
            let with = lib.get::<WithThreads>(b"fftw_plan_with_nthreads\0");
            match (init, with) {
                (Ok(init), Ok(with)) => Some((*init, *with)),
                _ => None,
            }
        };
        let Some((init, with)) = found else { continue };
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: no arguments; the planner lock is held. Calling it again for the same library is allowed.
        if unsafe { init() } == 0 {
            continue;
        }
        // FFTW keeps its worker threads waiting inside this code after a transform. Unloading it would
        // pull the code from under them, so it stays loaded until the process ends.
        std::mem::forget(lib);
        return Some(with);
    }
    None
}

/// A loaded FFTW. The pointers stay valid while `_lib` is alive, which is as long as this value.
pub struct Fftw {
    version: String,
    malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    plan_dft_1d: unsafe extern "C" fn(c_int, *mut f64, *mut f64, c_int, c_uint) -> Plan,
    plan_r2c_1d: unsafe extern "C" fn(c_int, *mut f64, *mut f64, c_uint) -> Plan,
    execute: unsafe extern "C" fn(Plan),
    destroy_plan: unsafe extern "C" fn(Plan),
    /// Valid for the rest of the process (see `load_threads`).
    with_threads: Option<WithThreads>,
    _lib: Library,
}

impl fmt::Debug for Fftw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fftw({})", self.version)
    }
}

/// Looks a function up and copies its address out; it is used only while the library is loaded.
macro_rules! sym {
    ($lib:expr, $name:literal, $ty:ty) => {{
        // SAFETY: the type is the one `fftw3.h` declares for this name (double precision API).
        let s: libloading::Symbol<'_, $ty> =
            unsafe { $lib.get(concat!($name, "\0").as_bytes()) }.map_err(|_| FftwError::Symbol($name.to_string()))?;
        *s
    }};
}

impl Fftw {
    /// Loads the library at `path` (or a name the system searches for) and looks up the functions.
    pub fn load(path: &Path) -> Result<Fftw, FftwError> {
        // SAFETY: loading runs the library's initialisers; the user chose this file, or it is the
        // downloaded archive's DLL (checked against the pinned hash), or a system library by name.
        let lib = unsafe { Library::new(path) }.map_err(|e| FftwError::Load(e.to_string()))?;
        let malloc = sym!(lib, "fftw_malloc", unsafe extern "C" fn(usize) -> *mut c_void);
        let free = sym!(lib, "fftw_free", unsafe extern "C" fn(*mut c_void));
        let plan_dft_1d = sym!(lib, "fftw_plan_dft_1d", unsafe extern "C" fn(c_int, *mut f64, *mut f64, c_int, c_uint) -> Plan);
        let plan_r2c_1d = sym!(lib, "fftw_plan_dft_r2c_1d", unsafe extern "C" fn(c_int, *mut f64, *mut f64, c_uint) -> Plan);
        let execute = sym!(lib, "fftw_execute", unsafe extern "C" fn(Plan));
        let destroy_plan = sym!(lib, "fftw_destroy_plan", unsafe extern "C" fn(Plan));
        // `fftw_version` is a `const char[]`, a data symbol: its address is the start of the text.
        // SAFETY: the symbol is read as a pointer to bytes and only if it exists; the text is NUL-terminated
        // and static in the library.
        let version = unsafe { lib.get::<*const c_char>(b"fftw_version\0") }
            .ok()
            .map(|s| unsafe { CStr::from_ptr(*s) }.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unknown".to_string());
        // before the first plan, as FFTW asks
        let with_threads = load_threads(path);
        Ok(Fftw { version, malloc, free, plan_dft_1d, plan_r2c_1d, execute, destroy_plan, with_threads, _lib: lib })
    }

    /// Whether this FFTW can plan for more than one thread.
    pub fn has_threads(&self) -> bool {
        self.with_threads.is_some()
    }

    /// The first FFTW that loads: a downloaded copy in the data folder, then the system's.
    pub fn find() -> Option<Fftw> {
        candidates().iter().find_map(|c| Fftw::load(c).ok())
    }

    /// The version text of the library, such as `fftw-3.3.5-sse2-avx`; it says which SIMD code it has.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The number part of [`version`](Fftw::version): `3.3.5`.
    pub fn short_version(&self) -> &str {
        self.version.strip_prefix("fftw-").unwrap_or(&self.version).split('-').next().unwrap_or("")
    }

    fn alloc(&self, doubles: usize) -> Result<*mut f64, FftwError> {
        // SAFETY: `fftw_malloc` takes a byte count and returns null or aligned memory of that size.
        let p = unsafe { (self.malloc)(doubles * size_of::<f64>()) } as *mut f64;
        if p.is_null() { Err(FftwError::Plan(doubles)) } else { Ok(p) }
    }

    /// An out-of-place forward complex plan of length `n` (`FFTW_MEASURE`, no time limit).
    ///
    /// Invariant of [`ComplexPlan`]: `input` and `output` come from `fftw_malloc` with room for `2 * n`
    /// doubles, are freed after the plan is destroyed and reached only through the struct; the plan was
    /// made for exactly these two buffers and this `n`.
    pub fn complex_plan(&self, n: usize) -> Result<ComplexPlan<'_>, FftwError> {
        self.complex_plan_threads(n, 1)
    }

    /// As [`complex_plan`](Fftw::complex_plan), on `threads` threads; an error for more than one without
    /// [`has_threads`](Fftw::has_threads). Same invariant.
    pub fn complex_plan_threads(&self, n: usize, threads: usize) -> Result<ComplexPlan<'_>, FftwError> {
        let len = c_int::try_from(n).map_err(|_| FftwError::Plan(n))?;
        let count = c_int::try_from(threads).map_err(|_| FftwError::Plan(n))?;
        if threads != 1 && self.with_threads.is_none() {
            return Err(FftwError::Plan(n));
        }
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        let (input, output) = (self.alloc(2 * n)?, self.alloc(2 * n)?);
        // SAFETY: the buffers have `2 * n` doubles; the planner lock is held. FFTW overwrites them while
        // planning, so they are zeroed after (the input is set before each use).
        let plan = unsafe {
            // the count is global state of the planner: set for this plan and put back, under the lock
            if let Some(with) = self.with_threads {
                with(count);
            }
            let plan = (self.plan_dft_1d)(len, input, output, FFTW_FORWARD, FFTW_MEASURE);
            if let Some(with) = self.with_threads {
                with(1);
            }
            plan
        };
        if plan.is_null() {
            // SAFETY: allocated above, freed once.
            unsafe {
                (self.free)(input as *mut c_void);
                (self.free)(output as *mut c_void);
            }
            return Err(FftwError::Plan(n));
        }
        // SAFETY: both buffers hold `2 * n` doubles.
        unsafe {
            std::ptr::write_bytes(input, 0, 2 * n);
            std::ptr::write_bytes(output, 0, 2 * n);
        }
        Ok(ComplexPlan { fftw: self, plan, input, output, n })
    }

    /// An out-of-place forward real-to-complex plan: `n` doubles in, `n / 2 + 1` bins out.
    ///
    /// Invariant of [`RealPlan`]: `input` has room for `n` doubles and `output` for `2 * (n / 2 + 1)`.
    pub fn real_plan(&self, n: usize) -> Result<RealPlan<'_>, FftwError> {
        self.real_plan_threads(n, 1)
    }

    /// As [`real_plan`](Fftw::real_plan), on `threads` threads (D101); an error for more than one without
    /// [`has_threads`](Fftw::has_threads). Same invariant.
    pub fn real_plan_threads(&self, n: usize, threads: usize) -> Result<RealPlan<'_>, FftwError> {
        let len = c_int::try_from(n).map_err(|_| FftwError::Plan(n))?;
        let count = c_int::try_from(threads).map_err(|_| FftwError::Plan(n))?;
        if threads != 1 && self.with_threads.is_none() {
            return Err(FftwError::Plan(n));
        }
        let bins = n / 2 + 1;
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        let (input, output) = (self.alloc(n)?, self.alloc(2 * bins)?);
        // SAFETY: the sizes are `n` and `2 * bins` doubles; the planner lock is held.
        let plan = unsafe {
            // the count is global state of the planner: set for this plan and put back, under the lock
            if let Some(with) = self.with_threads {
                with(count);
            }
            let plan = (self.plan_r2c_1d)(len, input, output, FFTW_MEASURE);
            if let Some(with) = self.with_threads {
                with(1);
            }
            plan
        };
        if plan.is_null() {
            // SAFETY: allocated above, freed once.
            unsafe {
                (self.free)(input as *mut c_void);
                (self.free)(output as *mut c_void);
            }
            return Err(FftwError::Plan(n));
        }
        // SAFETY: the sizes are as allocated.
        unsafe {
            std::ptr::write_bytes(input, 0, n);
            std::ptr::write_bytes(output, 0, 2 * bins);
        }
        Ok(RealPlan { fftw: self, plan, input, output, n })
    }
}

/// A forward complex plan with the two buffers it works on.
pub struct ComplexPlan<'a> {
    fftw: &'a Fftw,
    plan: Plan,
    input: *mut f64,
    output: *mut f64,
    n: usize,
}

impl ComplexPlan<'_> {
    /// Copies `2 * n` doubles (re, im pairs) into the input buffer.
    pub fn copy_input(&mut self, values: &[f64]) {
        assert_eq!(values.len(), 2 * self.n, "copy_input needs 2 * n doubles");
        // SAFETY: `input` holds `2 * n` doubles (struct invariant) and `&mut self` is unique.
        unsafe { std::slice::from_raw_parts_mut(self.input, 2 * self.n) }.copy_from_slice(values);
    }
    /// Runs the transform: input buffer to output buffer, forward, no scale. The input is kept.
    pub fn execute(&mut self) {
        // SAFETY: the plan belongs to these buffers (struct invariant); `&mut self` rules out a read.
        unsafe { (self.fftw.execute)(self.plan) }
    }
    /// The result of the last `execute`: `2 * n` doubles.
    pub fn output(&self) -> &[f64] {
        // SAFETY: `output` holds `2 * n` initialised doubles (zeroed at planning); the borrow keeps it unchanged.
        unsafe { std::slice::from_raw_parts(self.output, 2 * self.n) }
    }
}

impl Drop for ComplexPlan<'_> {
    fn drop(&mut self) {
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: each pointer is destroyed or freed once, the plan before the buffers it uses; lock held.
        unsafe {
            (self.fftw.destroy_plan)(self.plan);
            (self.fftw.free)(self.input as *mut c_void);
            (self.fftw.free)(self.output as *mut c_void);
        }
    }
}

/// A forward real-to-complex plan with its buffers.
pub struct RealPlan<'a> {
    fftw: &'a Fftw,
    plan: Plan,
    input: *mut f64,
    output: *mut f64,
    n: usize,
}

impl RealPlan<'_> {
    pub fn copy_input(&mut self, values: &[f64]) {
        assert_eq!(values.len(), self.n, "copy_input needs n doubles");
        // SAFETY: `input` holds `n` doubles (struct invariant) and `&mut self` is unique.
        unsafe { std::slice::from_raw_parts_mut(self.input, self.n) }.copy_from_slice(values);
    }
    pub fn execute(&mut self) {
        // SAFETY: the plan belongs to these buffers (struct invariant).
        unsafe { (self.fftw.execute)(self.plan) }
    }
    /// The `n / 2 + 1` bins of the last `execute` as `2 * (n / 2 + 1)` doubles.
    pub fn output(&self) -> &[f64] {
        // SAFETY: `output` holds `2 * (n / 2 + 1)` initialised doubles (struct invariant).
        unsafe { std::slice::from_raw_parts(self.output, 2 * (self.n / 2 + 1)) }
    }
}

impl Drop for RealPlan<'_> {
    fn drop(&mut self) {
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: each pointer is destroyed or freed once, the plan before the buffers it uses; lock held.
        unsafe {
            (self.fftw.destroy_plan)(self.plan);
            (self.fftw.free)(self.input as *mut c_void);
            (self.fftw.free)(self.output as *mut c_void);
        }
    }
}

/// The places to look for FFTW, in order: the copy this app downloaded, then what the system finds.
pub fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = crate::fetch::data_dir()
        && let Some(a) = archive_for(std::env::consts::OS, std::env::consts::ARCH) {
            v.push(dir.join("fftw").join(a.version).join(a.library));
        }
    let names: &[&str] = if cfg!(windows) {
        &["libfftw3-3.dll", "fftw3.dll"]
    } else if cfg!(target_os = "macos") {
        &["libfftw3.3.dylib", "/opt/homebrew/lib/libfftw3.dylib", "/usr/local/lib/libfftw3.dylib", "libfftw3.dylib"]
    } else {
        &["libfftw3.so.3", "libfftw3.so"]
    };
    v.extend(names.iter().map(PathBuf::from));
    v
}

/// What to type to get FFTW from the system's package manager (UI-23); the app runs none of them.
pub fn install_commands(os: &str) -> &'static [&'static str] {
    match os {
        "linux" => &["sudo apt install libfftw3-dev", "sudo dnf install fftw-devel"],
        "macos" => &["brew install fftw"],
        _ => &["vcpkg install fftw3"],
    }
}

/// An archive of FFTW that fftw.org publishes, which the app may download.
#[derive(Debug, PartialEq, Eq)]
pub struct Archive {
    pub url: &'static str,
    /// SHA-256 of the archive, in the source of the app: the site publishes none. It was computed on
    /// 2026-12-17 from the file served at the URL.
    pub sha256: &'static str,
    pub size: u64,
    pub version: &'static str,
    /// The DLL's name inside the archive and when stored.
    pub library: &'static str,
    /// The licence text, stored next to it.
    pub licence: &'static str,
}

/// The official 64-bit Windows DLLs of FFTW 3.3.5, cross-compiled with MinGW by the FFTW authors.
pub const WINDOWS_X64: Archive = Archive {
    url: "https://fftw.org/pub/fftw/fftw-3.3.5-dll64.zip",
    sha256: "cfd88dc0e8d7001115ea79e069a2c695d52c8947f5b4f3b7ac54a192756f439f",
    size: 3_112_216,
    version: "3.3.5",
    library: "libfftw3-3.dll",
    licence: "COPYING",
};

/// The archive for a system, if fftw.org has one: Windows x86-64 only.
pub fn archive_for(os: &str, arch: &str) -> Option<&'static Archive> {
    (os == "windows" && arch == "x86_64").then_some(&WINDOWS_X64)
}

fn hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads `archive`, checks its size and SHA-256, and stores the DLL and the licence in
/// `dir/fftw/<version>/`; a file that is already there and identical is kept. Nothing is stored if the check fails; nothing in the archive is run, and only the two named
/// entries are read from it. Returns the path of the DLL.
pub fn download(http: &dyn Http, archive: &Archive, dir: &Path) -> Result<PathBuf, FetchError> {
    let bytes = http.get(archive.url, archive.size)?;
    if bytes.len() as u64 != archive.size {
        return Err(FetchError::Mismatch { name: archive.url.to_string(), what: "the size" });
    }
    if hex(&bytes) != archive.sha256 {
        return Err(FetchError::Mismatch { name: archive.url.to_string(), what: "the SHA-256" });
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| FetchError::Format(e.to_string()))?;
    let target = dir.join("fftw").join(archive.version);
    std::fs::create_dir_all(&target).map_err(|e| FetchError::Io(format!("{}: {e}", target.display())))?;
    for name in [archive.library, archive.licence] {
        let mut entry = zip.by_name(name).map_err(|e| FetchError::Format(format!("{name}: {e}")))?;
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(64 << 20)
            .read_to_end(&mut data)
            .map_err(|e| FetchError::Format(format!("{name}: {e}")))?;
        let path = target.join(name);
        // a file that is there and the same is left alone: the DLL is locked while the app (or another program)
        // has it loaded, and replacing it would fail
        if std::fs::read(&path).is_ok_and(|have| have == data) {
            continue;
        }
        let part = target.join(format!("{name}.part"));
        std::fs::write(&part, &data).map_err(|e| FetchError::Io(format!("{}: {e}", part.display())))?;
        if let Err(e) = std::fs::rename(&part, &path) {
            let _ = std::fs::remove_file(&part);
            return Err(FetchError::Io(format!("{}: {e} (is it in use by a running program?)", path.display())));
        }
    }
    Ok(target.join(archive.library))
}
