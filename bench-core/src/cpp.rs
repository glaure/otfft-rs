//! The C++ OTFFT library (the DEWETRON fork), loaded at run time through its C interface (UI-20, UI-22).
//! This repository builds no C++: the user points to a shared library that the C++ project publishes.
//! Only ABI version 1 (`otfft_c.h`, `docs/spec/capi.md`) is known; any other version is refused and not called.
//!
//! This is the one module of the app with `unsafe`: loading a library and calling into it. The invariants
//! are stated at each block; `bench-core/tests/cpp.rs` runs the path against a real library when
//! `OTFFT_C_LIBRARY` names one.

use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::fmt;
use std::path::Path;

/// The interface version this module was written for (`OTFFT_C_ABI_VERSION`).
pub const ABI_VERSION: i32 = 1;

const OK: c_int = 0;
/// `OTFFT_C_AUTO`: the best backend the CPU supports, never AVX-512.
const AUTO: c_int = 0;

#[derive(Debug)]
pub enum CppError {
    /// The file could not be loaded (missing, wrong architecture, a dependency such as the OpenMP runtime missing).
    Load(String),
    /// A function of the interface is missing: not an otfft C library.
    Symbol(String),
    /// The library speaks another interface version.
    Abi { found: i32, known: i32 },
    /// The library refused the request (status name).
    Status(String),
}

impl fmt::Display for CppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CppError::Load(e) => write!(
                f,
                "cannot load the C++ OTFFT library: {e} (Linux needs libgomp.so.1, Windows the Visual C++ runtime with VCOMP140.DLL)"
            ),
            CppError::Symbol(s) => write!(f, "not a C++ OTFFT C library: function {s} not found"),
            CppError::Abi { found, known } => {
                write!(f, "the C++ OTFFT library has interface version {found}; this app knows version {known}")
            }
            CppError::Status(s) => write!(f, "the C++ OTFFT library says: {s}"),
        }
    }
}

impl std::error::Error for CppError {}

type Create = unsafe extern "C" fn(c_int, c_int, c_int, *mut c_int) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Isa = unsafe extern "C" fn(*const c_void) -> c_int;
type Fwd = unsafe extern "C" fn(*const c_void, *mut f64) -> c_int;
type RealFwd = unsafe extern "C" fn(*const c_void, *const f64, *mut f64) -> c_int;
type RealInv = unsafe extern "C" fn(*const c_void, *mut f64, *mut f64) -> c_int;

/// A loaded library. The function pointers stay valid while `_lib` is alive, which is as long as this value.
pub struct Cpp {
    version: String,
    path: std::path::PathBuf,
    /// Set once a plan on several threads was made: the library then stays loaded (see `keep_loaded`).
    kept: std::sync::Once,
    status_name: unsafe extern "C" fn(c_int) -> *const c_char,
    backend_name: unsafe extern "C" fn(c_int) -> *const c_char,
    alloc: unsafe extern "C" fn(usize) -> *mut f64,
    free: unsafe extern "C" fn(*mut f64),
    complex_create: Create,
    complex_destroy: Destroy,
    complex_isa: Isa,
    complex_fwd0: Fwd,
    complex_inv: Fwd,
    real_create: Create,
    real_destroy: Destroy,
    real_isa: Isa,
    real_fwd0: RealFwd,
    real_inv: RealInv,
    _lib: Library,
}

/// Takes one more reference to the library at `path` and never gives it back. OpenMP keeps its worker
/// threads waiting after a transform on several threads; unloading the library (and with it the OpenMP
/// runtime) would pull the code from under them.
fn keep_loaded(path: &Path) {
    // SAFETY: the library is already loaded from this path, so this only raises its reference count.
    if let Ok(lib) = unsafe { Library::new(path) } {
        std::mem::forget(lib);
    }
}

/// Looks a function up and copies its address out. The address is valid while the library stays loaded
/// (the caller keeps `lib` in the same struct).
macro_rules! sym {
    ($lib:expr, $name:literal, $ty:ty) => {{
        // SAFETY: the type is the one `otfft_c.h` (ABI 1) declares for this name; the version is checked
        // before any call; the pointer is used only while `lib` is alive.
        let s: libloading::Symbol<'_, $ty> =
            unsafe { $lib.get(concat!($name, "\0").as_bytes()) }.map_err(|_| CppError::Symbol($name.to_string()))?;
        *s
    }};
}

/// A `const char*` the library owns (static strings in ABI 1).
///
/// # Safety
/// `p` is null or points to a NUL-terminated string that lives as long as the library is loaded.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: by the caller's contract.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

impl Cpp {
    /// Loads `path`, checks the interface version, and looks up every function used.
    pub fn load(path: &Path) -> Result<Cpp, CppError> {
        // SAFETY: loading runs the library's initialisers; the user chose this file (UI-21) and a
        // downloaded one was checked against its SHA-256 first.
        let lib = unsafe { Library::new(path) }.map_err(|e| CppError::Load(e.to_string()))?;
        let abi_version = sym!(lib, "otfft_c_abi_version", unsafe extern "C" fn() -> c_int);
        // SAFETY: a function without arguments.
        let found = unsafe { abi_version() };
        if found != ABI_VERSION {
            return Err(CppError::Abi { found, known: ABI_VERSION });
        }
        let version = sym!(lib, "otfft_c_version", unsafe extern "C" fn() -> *const c_char);
        // SAFETY: returns a static string.
        let version = unsafe { text(version()) };
        Ok(Cpp {
            version,
            path: path.to_path_buf(),
            kept: std::sync::Once::new(),
            status_name: sym!(lib, "otfft_c_status_name", unsafe extern "C" fn(c_int) -> *const c_char),
            backend_name: sym!(lib, "otfft_c_backend_name", unsafe extern "C" fn(c_int) -> *const c_char),
            alloc: sym!(lib, "otfft_c_alloc", unsafe extern "C" fn(usize) -> *mut f64),
            free: sym!(lib, "otfft_c_free", unsafe extern "C" fn(*mut f64)),
            complex_create: sym!(lib, "otfft_c_complex_create_threads", Create),
            complex_destroy: sym!(lib, "otfft_c_complex_destroy", Destroy),
            complex_isa: sym!(lib, "otfft_c_complex_isa", Isa),
            complex_fwd0: sym!(lib, "otfft_c_complex_fwd0", Fwd),
            complex_inv: sym!(lib, "otfft_c_complex_inv", Fwd),
            real_create: sym!(lib, "otfft_c_real_create_threads", Create),
            real_destroy: sym!(lib, "otfft_c_real_destroy", Destroy),
            real_isa: sym!(lib, "otfft_c_real_isa", Isa),
            real_fwd0: sym!(lib, "otfft_c_real_fwd0", RealFwd),
            real_inv: sym!(lib, "otfft_c_real_inv", RealInv),
            _lib: lib,
        })
    }

    /// The code version of the library (`"11.6"`).
    pub fn version(&self) -> &str {
        &self.version
    }

    fn status(&self, code: c_int) -> CppError {
        // SAFETY: returns a static string for any value.
        CppError::Status(unsafe { text((self.status_name)(code)) })
    }

    fn backend(&self, code: c_int) -> String {
        // SAFETY: returns a static string for any value.
        unsafe { text((self.backend_name)(code)) }.to_lowercase()
    }

    /// 64-byte aligned memory for `doubles` values, zeroed (CAPI-6).
    pub fn buffer(&self, doubles: usize) -> Result<Buffer<'_>, CppError> {
        // SAFETY: `alloc` takes a count and returns null or memory for that many doubles.
        let ptr = unsafe { (self.alloc)(doubles) };
        if ptr.is_null() {
            return Err(CppError::Status("out of memory".to_string()));
        }
        // SAFETY: `ptr` is valid for `doubles` writes.
        unsafe { std::ptr::write_bytes(ptr, 0, doubles) };
        Ok(Buffer { cpp: self, ptr, len: doubles })
    }

    /// A complex plan of length `n` on one thread, backend chosen by the library (never AVX-512).
    pub fn complex_plan(&self, n: usize) -> Result<ComplexPlan<'_>, CppError> {
        self.complex_plan_threads(n, 1)
    }

    /// A complex plan of length `n` on at most `threads` threads (CAPI-9); short lengths stay on one.
    pub fn complex_plan_threads(&self, n: usize, threads: usize) -> Result<ComplexPlan<'_>, CppError> {
        // 0 would mean "whatever OpenMP is set to"
        if threads == 0 {
            return Err(CppError::Status("zero threads".to_string()));
        }
        if threads > 1 {
            self.kept.call_once(|| keep_loaded(&self.path));
        }
        let (plan, status) = self.create(self.complex_create, n, threads);
        if plan.is_null() {
            return Err(self.status(status));
        }
        // SAFETY: `plan` is a live plan of this library.
        let isa = self.backend(unsafe { (self.complex_isa)(plan) });
        Ok(ComplexPlan { cpp: self, plan, isa, n })
    }

    /// A real plan of even length `n` on one thread.
    pub fn real_plan(&self, n: usize) -> Result<RealPlan<'_>, CppError> {
        self.real_plan_threads(n, 1)
    }

    /// A real plan of even length `n` on at most `threads` threads (CAPI-9, D102); short lengths stay on one.
    pub fn real_plan_threads(&self, n: usize, threads: usize) -> Result<RealPlan<'_>, CppError> {
        // 0 would mean "whatever OpenMP is set to"
        if threads == 0 {
            return Err(CppError::Status("zero threads".to_string()));
        }
        if threads > 1 {
            self.kept.call_once(|| keep_loaded(&self.path));
        }
        let (plan, status) = self.create(self.real_create, n, threads);
        if plan.is_null() {
            return Err(self.status(status));
        }
        // SAFETY: `plan` is a live plan of this library.
        let isa = self.backend(unsafe { (self.real_isa)(plan) });
        Ok(RealPlan { cpp: self, plan, isa, n })
    }

    fn create(&self, f: Create, n: usize, threads: usize) -> (*mut c_void, c_int) {
        let mut status: c_int = OK;
        let (Ok(n), Ok(threads)) = (c_int::try_from(n), c_int::try_from(threads)) else { return (std::ptr::null_mut(), 1) };
        // SAFETY: `status` is a valid out pointer; the library returns a plan or null and sets the status.
        let plan = unsafe { f(n, AUTO, threads, &mut status) };
        (plan, status)
    }
}

/// Memory from `otfft_c_alloc`, freed on drop.
pub struct Buffer<'a> {
    cpp: &'a Cpp,
    ptr: *mut f64,
    len: usize,
}

impl Buffer<'_> {
    pub fn as_slice(&self) -> &[f64] {
        // SAFETY: `ptr` is valid for `len` doubles, initialised (zeroed at allocation), until drop.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
    pub fn as_mut_slice(&mut self) -> &mut [f64] {
        // SAFETY: as above, and `&mut self` is the only access.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        // SAFETY: `ptr` came from `otfft_c_alloc` of the same library and is freed once.
        unsafe { (self.cpp.free)(self.ptr) }
    }
}

/// A forward complex plan, in place on `2 * n` doubles (interleaved), no scale (`fwd0`).
pub struct ComplexPlan<'a> {
    cpp: &'a Cpp,
    plan: *mut c_void,
    isa: String,
    n: usize,
}

impl ComplexPlan<'_> {
    /// The backend the plan really uses (`"avx2"`).
    pub fn isa(&self) -> &str {
        &self.isa
    }
    pub fn fwd0(&self, data: &mut Buffer<'_>) -> Result<(), CppError> {
        assert!(data.len >= 2 * self.n, "buffer too short for the plan");
        // SAFETY: the plan is live; `data` is 64-byte aligned (CAPI-6) with at least `2 * n` doubles; the
        // plan is used from this thread only (the type is not `Send`, CAPI-7).
        let status = unsafe { (self.cpp.complex_fwd0)(self.plan, data.ptr) };
        if status == OK { Ok(()) } else { Err(self.cpp.status(status)) }
    }
    /// The inverse transform in place, no scale (`otfft_c_complex_inv`): `fwd0` then `inv` gives `n` times
    /// the input.
    pub fn inv(&self, data: &mut Buffer<'_>) -> Result<(), CppError> {
        assert!(data.len >= 2 * self.n, "buffer too short for the plan");
        // SAFETY: as for `fwd0`.
        let status = unsafe { (self.cpp.complex_inv)(self.plan, data.ptr) };
        if status == OK { Ok(()) } else { Err(self.cpp.status(status)) }
    }
}

impl Drop for ComplexPlan<'_> {
    fn drop(&mut self) {
        // SAFETY: created by this library, destroyed once.
        unsafe { (self.cpp.complex_destroy)(self.plan) }
    }
}

/// A forward real plan: `n` doubles in, `2 * n` doubles out, the whole spectrum (CAPI-4), no scale.
pub struct RealPlan<'a> {
    cpp: &'a Cpp,
    plan: *mut c_void,
    isa: String,
    n: usize,
}

impl RealPlan<'_> {
    pub fn isa(&self) -> &str {
        &self.isa
    }
    pub fn fwd0(&self, input: &Buffer<'_>, out: &mut Buffer<'_>) -> Result<(), CppError> {
        assert!(input.len >= self.n && out.len >= 2 * self.n, "buffers too short for the plan");
        // SAFETY: the plan is live; both buffers are aligned, long enough, and distinct allocations
        // (they cannot overlap, CAPI-4); `input` is not changed by the forward transform.
        let status = unsafe { (self.cpp.real_fwd0)(self.plan, input.ptr, out.ptr) };
        if status == OK { Ok(()) } else { Err(self.cpp.status(status)) }
    }
    /// The inverse transform, no scale (`otfft_c_real_inv`): the whole spectrum (`2 n` doubles) in `input`,
    /// which the library destroys, `n` real values out; `fwd0` then `inv` gives `n` times the signal.
    pub fn inv(&self, input: &mut Buffer<'_>, out: &mut Buffer<'_>) -> Result<(), CppError> {
        assert!(input.len >= 2 * self.n && out.len >= self.n, "buffers too short for the plan");
        // SAFETY: the plan is live; both buffers are aligned, long enough, and distinct allocations (they
        // cannot overlap, CAPI-4); `input` may be changed, which `&mut` allows.
        let status = unsafe { (self.cpp.real_inv)(self.plan, input.ptr, out.ptr) };
        if status == OK { Ok(()) } else { Err(self.cpp.status(status)) }
    }
}

impl Drop for RealPlan<'_> {
    fn drop(&mut self) {
        // SAFETY: created by this library, destroyed once.
        unsafe { (self.cpp.real_destroy)(self.plan) }
    }
}

impl fmt::Debug for Cpp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cpp(version {})", self.version)
    }
}
