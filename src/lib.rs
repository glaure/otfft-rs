//! Stockham FFT after OTFFT by OK Ojisan (Takuya OKAHISA).
//!
//! Scalar Stockham autosort FFT for power-of-two lengths, in several algorithm classes (`Kernel`):
//! radix-4 stages (`Dif4`), radix-8 stages in tiles (`Dif8`) and radix-16 stages in
//! tiles (`Dif16`), decimation in time (`Dit4`, `Dit8`, `Dit16`), each ending with a smaller stage when `log2(N)` does not fit (step 3). It is the correctness baseline that the
//! SIMD versions are measured against.
//!
//! The names and scales follow the C++ library (`fwd` divides by N, `inv` does not):
//!
//! | forward | inverse | scale |
//! | --- | --- | --- |
//! | `fwd`, `fwdn` | `invn` | 1/N |
//! | `fwd0` | `inv`, `inv0` | none |
//! | `fwdu` | `invu` | 1/sqrt(N) |
//!
//! ```
//! use otfft_rs::{Complex, ComplexFft};
//!
//! let fft = ComplexFft::new(8).unwrap();
//! let mut x = vec![Complex::new(1.0, 0.0); 8];
//! fft.fwd_alloc(&mut x); // a constant signal: all of the energy is in bin 0
//! assert!((x[0].re - 1.0).abs() < 1e-12);
//! assert!(x[1].abs() < 1e-12);
//! fft.inv_alloc(&mut x); // inv undoes fwd
//! assert!((x[3].re - 1.0).abs() < 1e-12);
//! ```

mod affinity;
mod bluestein;
mod dct;
mod mixed;
mod pool;
mod real;
mod small;
mod threads;
mod tuning;
mod two_mixed;
#[cfg(target_arch = "x86_64")]
mod avx2;
#[cfg(target_arch = "x86_64")]
mod avx512;
#[cfg(target_arch = "x86_64")]
mod sse2;
#[cfg(target_arch = "aarch64")]
mod neon;

pub use dct::RealDct;
pub use real::RealFft;
pub use tuning::{Tuning, TuningError, isa_from_name, isa_name, kernel_name};

use std::f64::consts::PI;
use std::fmt;
use std::ops::{Add, Mul, Sub};

/// A complex number of two `f64`, with the same layout as `OTFFT::complex_t` of the C++ library.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const fn new(re: f64, im: f64) -> Self {
        Complex { re, im }
    }

    pub fn conj(self) -> Self {
        Complex::new(self.re, -self.im)
    }

    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// `exp(i * theta)`.
    pub fn expj(theta: f64) -> Self {
        let (s, c) = theta.sin_cos();
        Complex::new(c, s)
    }

    fn scale(self, k: f64) -> Self {
        Complex::new(self.re * k, self.im * k)
    }
}

impl Add for Complex {
    type Output = Complex;
    fn add(self, o: Complex) -> Complex {
        Complex::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for Complex {
    type Output = Complex;
    fn sub(self, o: Complex) -> Complex {
        Complex::new(self.re - o.re, self.im - o.im)
    }
}

impl Mul for Complex {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}

/// Why a plan or a transform call was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The length is 0, or is not a power of two where only powers of two work (`with_kernel`, the
    /// real FFT, the DCT).
    UnsupportedLength(usize),
    /// A buffer does not have the length of the plan.
    WrongBufferLength { expected: usize, got: usize },
    /// The plan asks for an instruction set that this CPU (or this build) does not have.
    IsaUnavailable(Isa),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnsupportedLength(n) => write!(f, "length {n} is not supported"),
            Error::WrongBufferLength { expected, got } => {
                write!(f, "buffer has {got} elements, the plan is for {expected}")
            }
            Error::IsaUnavailable(isa) => write!(f, "the instruction set {isa:?} is not available"),
        }
    }
}

impl std::error::Error for Error {}

/// The instruction set of the stages. `Scalar` is plain Rust and always available; `Sse2` (D28)
/// needs the CPU feature SSE2, which every x86-64 CPU has, and gives the same result as `Scalar`
/// bit for bit, one value per vector; `Neon` (D34) is the same on AArch64, one value per vector, and needs the CPU
/// feature NEON, which every AArch64 CPU has; `Avx2` needs
/// the CPU feature AVX2, found at run time (D17), and gives the same result as `Scalar` bit for
/// bit. `Avx2Fma` needs AVX2 and FMA and uses a fused multiply-add in the complex multiplication
/// (D24): its result differs from the others in the last bits, by rounding. `Avx512` (PLN-8, D153)
/// needs AVX2 and the AVX-512 subsets F, DQ and VL: the stages of `Avx2` compiled with AVX-512
/// enabled (EVEX encoding, 32 vector registers), with the same result as `Scalar` bit for bit.
/// Kernels without an AVX2 form (`Kernel::has_avx2`) run their scalar stages under any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Isa {
    Scalar,
    Sse2,
    Neon,
    Avx2,
    Avx2Fma,
    Avx512,
}

impl Isa {
    /// Every instruction set, scalar first.
    pub const ALL: &'static [Isa] = &[Isa::Scalar, Isa::Sse2, Isa::Neon, Isa::Avx2, Isa::Avx2Fma, Isa::Avx512];

    /// Whether the plan runs the stages of `avx2.rs` (`Avx2`, `Avx2Fma` and `Avx512`): the same classes,
    /// tables and paths, in one of the three modules compiled from them.
    pub(crate) fn has_avx2_stages(self) -> bool {
        matches!(self, Isa::Avx2 | Isa::Avx2Fma | Isa::Avx512)
    }

    /// Whether the plan's stages give the bits of `Scalar` with AVX2 (`Avx2`, `Avx512`): the paths that
    /// exist only in the plain form (mixed radices, the mixed two-phase transform) run under them.
    pub(crate) fn has_plain_avx2(self) -> bool {
        matches!(self, Isa::Avx2 | Isa::Avx512)
    }

    /// The best instruction set of this CPU that gives the result of `Scalar` bit for bit: `Avx512`
    /// (D155), else `Avx2`, else `Sse2` (D40), else `Scalar`. `Avx2Fma` is chosen only by asking for it
    /// (D24), and `Neon` is not chosen yet (D34).
    pub fn detect() -> Isa {
        Isa::choose(Isa::Avx512.is_available(), Isa::Avx2.is_available(), Isa::Sse2.is_available())
    }

    /// The choice of `detect` for a CPU that has AVX-512 (with AVX2) or not, AVX2 or not, SSE2 or not.
    fn choose(avx512: bool, avx2: bool, sse2: bool) -> Isa {
        if avx512 && avx2 {
            Isa::Avx512
        } else if avx2 {
            Isa::Avx2
        } else if sse2 {
            Isa::Sse2
        } else {
            Isa::Scalar
        }
    }

    /// Whether this CPU can run the stages of this instruction set.
    pub fn is_available(self) -> bool {
        match self {
            Isa::Scalar => true,
            #[cfg(target_arch = "x86_64")]
            Isa::Sse2 => std::arch::is_x86_feature_detected!("sse2"),
            #[cfg(target_arch = "x86_64")]
            Isa::Avx2 => std::arch::is_x86_feature_detected!("avx2"),
            #[cfg(target_arch = "x86_64")]
            Isa::Avx2Fma => {
                std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
            }
            #[cfg(target_arch = "x86_64")]
            Isa::Avx512 => {
                std::arch::is_x86_feature_detected!("avx2")
                    && std::arch::is_x86_feature_detected!("avx512f")
                    && std::arch::is_x86_feature_detected!("avx512dq")
                    && std::arch::is_x86_feature_detected!("avx512vl")
            }
            #[cfg(target_arch = "aarch64")]
            Isa::Neon => std::arch::is_aarch64_feature_detected!("neon"),
            #[cfg(not(target_arch = "aarch64"))]
            Isa::Neon => false,
            #[cfg(not(target_arch = "x86_64"))]
            Isa::Sse2 | Isa::Avx2 | Isa::Avx2Fma | Isa::Avx512 => false,
        }
    }
}

/// Direction of the transform: the sign of the exponent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Inverse,
}

/// Scale applied to the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    None,
    /// 1/N
    Length,
    /// 1/sqrt(N)
    Unitary,
}

/// The algorithm class of a transform: the largest radix of its Stockham stages, with the names
/// of the C++ classes (`DIF4`, `DIF8`; decimation in frequency). All classes give the same result
/// up to rounding; which one is the fastest depends on the CPU, the compiler and the length (the
/// C++ library measures it with `ffttune`, README step 8), so the choice is part of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kernel {
    /// Radix-4 stages, one radix-2 stage at the end when `log2(N)` is odd.
    Dif4,
    /// Radix-8 stages in tiles, then one radix-4 or radix-2 stage when `log2(N)` is not a
    /// multiple of 3.
    Dif8,
    /// Radix-16 stages in tiles, then one radix-8, radix-4 or radix-2 stage when `log2(N)` is not
    /// a multiple of 4.
    Dif16,
    /// Decimation in time with radix-4 stages (the twiddle factors multiply the inputs of a
    /// butterfly, and the stages run from the shortest sub-transform to the longest); one radix-2
    /// stage first when `log2(N)` is odd.
    Dit4,
    /// Decimation in time with radix-8 stages; one radix-2 or radix-4 stage first when `log2(N)`
    /// is not a multiple of 3.
    Dit8,
    /// Decimation in time with radix-16 stages; one radix-2, radix-4 or radix-8 stage first when
    /// `log2(N)` is not a multiple of 4.
    Dit16,
}

impl Kernel {
    /// Every class, in the order of the radix.
    pub const ALL: &'static [Kernel] = &[Kernel::Dif4, Kernel::Dif8, Kernel::Dif16, Kernel::Dit4, Kernel::Dit8, Kernel::Dit16];

    /// The class that `ComplexFft::new` picks for length `n` on this CPU: `default_for_isa` with
    /// `Isa::detect()`. A fixed rule from the measurements of `docs/benchmarks.md`; a `Tuning`
    /// (README step 8, D47) replaces it for the lengths it lists.
    pub fn default_for(n: usize) -> Kernel {
        Kernel::default_for_isa(n, Isa::detect())
    }

    /// The class that `ComplexFft::new` picks for length `n` with the instruction set `isa`
    /// (D23): `Dif4` with AVX2 up to 2^19, where it was the faster one (B15), and `Dif8` for
    /// scalar stages (B6) and for the longer lengths. SSE2 follows the same rule (D40, B26). With AVX2,
    /// 2^6 and 2^9 take `Dif8` and 2^7 `Dif16`, whose first stages have a table of their own there (D119,
    /// B72; D120, B73).
    ///
    /// `Avx512` takes `Dif8` from 2^6, whose middle stages have a 512-bit form there (D154, B102), except
    /// at 2^7, where `Dif16` with its one-function transform (`dif16_128`, D138) is faster (D155, B103).
    pub fn default_for_isa(n: usize, isa: Isa) -> Kernel {
        if isa == Isa::Avx512 && n >= 64 && n != 128 {
            return Kernel::Dif8;
        }
        if isa.has_avx2_stages() && matches!(n, 64 | 512) {
            return Kernel::Dif8;
        }
        if isa.has_avx2_stages() && n == 128 {
            return Kernel::Dif16;
        }
        if (isa == Isa::Sse2 || isa.has_avx2_stages()) && n <= 1 << 19 { Kernel::Dif4 } else { Kernel::Dif8 }
    }

    /// Whether the class has stages in AVX2 form: every class has (D17 to D27). Some stages stay
    /// scalar in every class: the radix-2 stage, and a stage with a single butterfly (which a
    /// plan of a few values has).
    pub fn has_avx2(self) -> bool {
        matches!(
            self,
            Kernel::Dif4 | Kernel::Dif8 | Kernel::Dif16 | Kernel::Dit4 | Kernel::Dit8 | Kernel::Dit16
        )
    }

    /// Whether the class has stages in NEON form (`Isa::Neon`, D34): every class has (D34 to D39).
    /// The radix-2 stage stays scalar.
    pub fn has_neon(self) -> bool {
        matches!(
            self,
            Kernel::Dif4 | Kernel::Dif8 | Kernel::Dif16 | Kernel::Dit4 | Kernel::Dit8 | Kernel::Dit16
        )
    }

    /// Whether the class has stages in SSE2 form (`Isa::Sse2`, D28): every class has (D28 to D33).
    /// The radix-2 stage stays scalar.
    pub fn has_sse2(self) -> bool {
        matches!(
            self,
            Kernel::Dif4 | Kernel::Dif8 | Kernel::Dif16 | Kernel::Dit4 | Kernel::Dit8 | Kernel::Dit16
        )
    }

    /// Largest radix of the stages.
    fn radix(self) -> usize {
        match self {
            Kernel::Dif4 | Kernel::Dit4 => 4,
            Kernel::Dif8 | Kernel::Dit8 => 8,
            Kernel::Dif16 | Kernel::Dit16 => 16,
        }
    }
}

/// `v * k` in a stage that scales, `v` itself otherwise (no multiplication by 1).
#[inline]
fn scale_if<const SCALE: bool>(v: Complex, k: f64) -> Complex {
    if SCALE { v.scale(k) } else { v }
}

/// Calls a stage that can be the last one, with `SCALE` set if there is a factor.
macro_rules! scaled {
    ($factor:expr, $plan:ident.$stage:ident($($arg:expr),*)) => {
        match $factor {
            Some(k) => $plan.$stage::<true>($($arg,)* k),
            None => $plan.$stage::<false>($($arg,)* 1.0),
        }
    };
}

/// Calls the AVX2 form of a stage in the module of the plan's instruction set (`avx2::plain` for
/// `Isa::Avx2`, `avx2::fused` for `Isa::Avx2Fma`, `avx2::evex` for `Isa::Avx512`) and returns, when `$cond` holds and the plan has
/// one of them; otherwise it does nothing.
#[cfg(target_arch = "x86_64")]
macro_rules! avx2_stage {
    ($plan:ident, $cond:expr, $f:ident $(::<$g:ident>)? ($($arg:expr),*)) => {
        if $cond {
            // SAFETY: a plan has `Isa::Avx2`, `Isa::Avx2Fma` or `Isa::Avx512` only if `with_kernel_isa`
            // found the CPU features of that instruction set.
            match $plan.isa {
                Isa::Avx2 => return unsafe { avx2::plain::$f$(::<$g>)?($($arg),*) },
                Isa::Avx2Fma => return unsafe { avx2::fused::$f$(::<$g>)?($($arg),*) },
                Isa::Avx512 => return unsafe { avx2::evex::$f$(::<$g>)?($($arg),*) },
                Isa::Scalar | Isa::Sse2 | Isa::Neon => {}
            }
        }
    };
}

/// The same for the 512-bit form of a stage (`Isa::Avx512`, D154), tried before its AVX2 form.
#[cfg(target_arch = "x86_64")]
macro_rules! avx512_stage {
    ($plan:ident, $cond:expr, $f:ident $(::<$g:ident>)? ($($arg:expr),*)) => {
        if $cond && $plan.isa == Isa::Avx512 {
            // SAFETY: a plan has `Isa::Avx512` only if `with_kernel_isa` found the CPU features.
            return unsafe { avx512::$f$(::<$g>)?($($arg),*) };
        }
    };
}

/// The same for the NEON form of a stage (`Isa::Neon`).
#[cfg(target_arch = "aarch64")]
macro_rules! neon_stage {
    ($plan:ident, $cond:expr, $f:ident $(::<$g:ident>)? ($($arg:expr),*)) => {
        if $cond && $plan.isa == Isa::Neon {
            // SAFETY: a plan has `Isa::Neon` only if `with_kernel_isa` found the CPU feature.
            return unsafe { neon::$f$(::<$g>)?($($arg),*) };
        }
    };
}

/// The same for the SSE2 form of a stage (`Isa::Sse2`).
#[cfg(target_arch = "x86_64")]
macro_rules! sse2_stage {
    ($plan:ident, $cond:expr, $f:ident $(::<$g:ident>)? ($($arg:expr),*)) => {
        if $cond && $plan.isa == Isa::Sse2 {
            // SAFETY: a plan has `Isa::Sse2` only if `with_kernel_isa` found the CPU feature.
            return unsafe { sse2::$f$(::<$g>)?($($arg),*) };
        }
    };
}

/// Plan of a complex in-place FFT of a power-of-two length. The plan holds only the twiddle
/// factors, so it can be shared between threads; every call brings its own scratch buffer.
#[derive(Clone, Debug)]
pub struct ComplexFft {
    n: usize,
    kernel: Kernel,
    isa: Isa,
    /// `exp(-2 pi i k / n)` for `k` in `0..n` (a stage reads up to index `(radix - 1) n / radix`)
    twiddle: Vec<Complex>,
    /// The radices of a mixed-radix plan (D44), largest first; empty for a power of two, where
    /// `kernel` and `isa` choose the stages.
    radices: Vec<usize>,
    /// The data of a Bluestein plan (D45), for a length with a prime factor above 7.
    bluestein: Option<Box<bluestein::Bluestein>>,
    /// The two-phase plan on several threads (D46); `None` for one thread.
    threaded: Option<Box<threads::TwoPhase>>,
    /// The two-phase plan of a length that is not a power of two, on one thread (D60).
    two_mixed: Option<Box<two_mixed::TwoPhaseMixed>>,
    /// Whether `process` runs the straight-line transform of `small` (D49): a plan from `new` for
    /// the lengths 2, 4, 8 and 16.
    straight: bool,
    /// Whether `process` runs the register transform `small_dft` of `avx2` (a plan from `new`,
    /// lengths 16 and 32, with AVX2).
    small_simd: bool,
    /// Whether the class is the one `new` picks (`Kernel::default_for_isa`): the tiles of a two-phase plan
    /// then get the class `new` picks for the tile length (D111); a plan with a chosen class keeps it there.
    default_kernel: bool,
    /// The twiddle factors of the first stage in AVX2, of radix `R` = 8 (`Dif8`, D119) or 16 (`Dif16`,
    /// D120): `exp(-2 pi i r t / n)` at `(r - 1) * (n / R + FIRST_PAD) + t` for `r` in `1..R` and `t` in
    /// `0..n / R` (D135), so
    /// that one 256-bit load gives those of `t` and `t + 1`. Filled for such a plan with AVX2 from `2 R`
    /// to `FIRST_TABLE_MAX`; empty otherwise.
    #[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // filled and read with AVX2 only
    first: Vec<Complex>,
}

impl ComplexFft {
    /// Plan for length `n` (at least 1): a power of two gets the default class for that length;
    /// another length made of the prime factors 2, 3, 5 and 7 gets the mixed-radix stages (D44,
    /// AVX2, SSE2 or scalar stages by the CPU, D65); any other length gets Bluestein's algorithm (D45),
    /// with the instruction set of its power-of-two FFT. Only 0 is refused. A plan that is not for a
    /// power of two has no class: `kernel()` is `None`.
    ///
    /// With AVX2, a plan of 2^15 from `new` takes `Dif8` (five stages against eight of `Dif4`), not
    /// `Kernel::default_for_isa`, which plans inside other plans keep (D145): the half plan of `RealFft`,
    /// whose work space lies on the data's 4 KB grid, where `Dif8` is slower (D125, B94), Bluestein's
    /// inner plan and the parts of the mixed and two-phase plans.
    pub fn new(n: usize) -> Result<Self, Error> {
        Self::new_with(n, |n, isa| {
            if isa.has_avx2_stages() && n == 1 << 15 { Kernel::Dif8 } else { Kernel::default_for_isa(n, isa) }
        })
    }

    /// `new` with the class of `Kernel::default_for_isa` at every length (D145): for the plans that other
    /// plans hold.
    pub(crate) fn new_inner(n: usize) -> Result<Self, Error> {
        Self::new_with(n, Kernel::default_for_isa)
    }

    fn new_with(n: usize, class: fn(usize, Isa) -> Kernel) -> Result<Self, Error> {
        if n != 0 && !n.is_power_of_two() {
            return Self::other_length(n);
        }
        let isa = Isa::detect();
        let mut plan = Self::with_kernel_isa(n, class(n, isa), isa)?;
        plan.small_simd = cfg!(target_arch = "x86_64")
            && plan.isa.has_avx2_stages()
            && (matches!(n, 16 | 32)
                || n == 64 && plan.kernel == Kernel::Dif8 && !plan.first.is_empty()
                || n == 128 && plan.kernel == Kernel::Dif16 && !plan.first.is_empty());
        plan.straight = small::has(n) && !plan.small_simd;
        plan.default_kernel = true;
        // the lengths where the two-phase transform on one thread is faster (D50, B32)
        Ok(plan.with_threads(1))
    }

    /// Plan for a length that is not a power of two: mixed-radix stages (D44), or Bluestein's
    /// algorithm (D45) for a prime factor above 7.
    fn other_length(n: usize) -> Result<Self, Error> {
        let Some(radices) = mixed::radices(n) else {
            let bluestein = bluestein::Bluestein::new(n)?;
            let isa = bluestein.isa();
            return Ok(ComplexFft {
                first: Vec::new(),
                n,
                kernel: Kernel::Dif4,
                isa,
                twiddle: Vec::new(),
                radices: Vec::new(),
                bluestein: Some(Box::new(bluestein)),
                threaded: None, two_mixed: None,
                straight: false,
                small_simd: false,
                default_kernel: false,
            });
        };
        // AVX2, else SSE2 (D65), else scalar stages; NEON is not chosen (D34, D65)
        let isa = match Isa::detect() {
            isa @ (Isa::Avx2 | Isa::Avx512 | Isa::Sse2) => isa,
            _ => Isa::Scalar,
        };
        Ok(Self::mixed_plan(n, radices, isa))
    }

    fn mixed_plan(n: usize, radices: Vec<usize>, isa: Isa) -> Self {
        let twiddle = (0..n).map(|k| Complex::expj(-2.0 * PI * k as f64 / n as f64)).collect();
        let plan = ComplexFft { n, kernel: Kernel::Dif4, isa, twiddle, radices, bluestein: None, threaded: None, two_mixed: None, straight: false, small_simd: false, default_kernel: false, first: Vec::new() };
        // the lengths where the two-phase transform on one thread is faster (D60, B46)
        plan.with_threads(1)
    }

    /// Plan for length `n` of any kind that `new` accepts except Bluestein's (a power of two, or a
    /// length of the prime factors 2, 3, 5 and 7), with the instruction set `isa`; `IsaUnavailable`
    /// if this CPU lacks it, or for `Avx2Fma` with a mixed length (D54), `UnsupportedLength` for
    /// a length with another prime factor. A power of two gets the default class for the set.
    pub fn with_isa(n: usize, isa: Isa) -> Result<Self, Error> {
        if !isa.is_available() {
            return Err(Error::IsaUnavailable(isa));
        }
        if n == 0 || n.is_power_of_two() {
            return Self::with_kernel_isa(n, Kernel::default_for_isa(n, isa), isa);
        }
        match mixed::radices(n) {
            Some(r) if isa != Isa::Avx2Fma => Ok(Self::mixed_plan(n, r, isa)),
            Some(_) => Err(Error::IsaUnavailable(isa)),
            None => Err(Error::UnsupportedLength(n)),
        }
    }

    /// Plan for length `n` with the given algorithm class and the best instruction set of this CPU
    /// (a power of two only).
    /// The longest plan that gets the table of its first radix-8 or radix-16 stage (`first`, D119, D120):
    /// above it the table would cost more memory than the scalar loads it saves are worth.
    const FIRST_TABLE_MAX: usize = 1 << 16;

    /// The values after each row of `first` that no stage reads (D135): rows `n / R + FIRST_PAD` values
    /// apart, not `n / R`, so that from `n / R = 256` (4 KB) the rows do not all fall into the same set of
    /// the L1 cache, where they would evict each other and the data's lines.
    const FIRST_PAD: usize = 8;

    /// The radix of the first stage that has a table (`first`) in a plan of class `kernel` with `isa` and
    /// length `n`, if any (D119, D120).
    fn first_table_radix(n: usize, kernel: Kernel, isa: Isa) -> Option<usize> {
        let r = match kernel {
            Kernel::Dif8 => 8,
            Kernel::Dif16 => 16,
            _ => return None,
        };
        (isa.has_avx2_stages() && (2 * r..=Self::FIRST_TABLE_MAX).contains(&n)).then_some(r)
    }

    pub fn with_kernel(n: usize, kernel: Kernel) -> Result<Self, Error> {
        Self::with_kernel_isa(n, kernel, Isa::detect())
    }

    /// Plan for length `n` with the given algorithm class and instruction set; `IsaUnavailable`
    /// if this CPU lacks it.
    pub fn with_kernel_isa(n: usize, kernel: Kernel, isa: Isa) -> Result<Self, Error> {
        if !isa.is_available() {
            return Err(Error::IsaUnavailable(isa));
        }
        if n == 0 || !n.is_power_of_two() {
            return Err(Error::UnsupportedLength(n));
        }
        let twiddle: Vec<Complex> = (0..n).map(|k| Complex::expj(-2.0 * PI * k as f64 / n as f64)).collect();
        let first = match Self::first_table_radix(n, kernel, isa) {
            Some(radix) => {
                let span = n / radix;
                let row = span + Self::FIRST_PAD;
                let mut first = vec![Complex::default(); (radix - 1) * row];
                for r in 1..radix {
                    for t in 0..span {
                        first[(r - 1) * row + t] = twiddle[r * t];
                    }
                }
                first
            }
            None => Vec::new(),
        };
        Ok(ComplexFft { n, kernel, isa, twiddle, radices: Vec::new(), bluestein: None, threaded: None, two_mixed: None, straight: false, small_simd: false, default_kernel: false, first })
    }

    /// The algorithm class of this plan; `None` for a mixed-radix plan, which has none (D44).
    pub fn kernel(&self) -> Option<Kernel> {
        (self.radices.is_empty() && self.bluestein.is_none()).then_some(self.kernel)
    }

    /// The instruction set of this plan.
    pub fn isa(&self) -> Isa {
        self.isa
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Plan for `n` with the class that `tuning` names for the length on `Isa::detect()`; with `Avx512`,
    /// where the table has no `avx512` entry, the class of its `avx2` entry on `Avx512` (D155: the same
    /// classes, and the tables written before the set existed keep working, as C++ D93 does); where the
    /// table has none, with its `avx2fma` entry for the length if the CPU has AVX2 and FMA (D130: a
    /// table written with `ffttune --isa avx2fma` opts in to the fused multiply-add, which `detect`
    /// never chooses, D24); else the default class (`Kernel::default_for_isa`) on `Isa::detect()`. A
    /// length that is not a power of two is planned as `new` does (the table is for powers of two).
    pub fn with_tuning(n: usize, tuning: &Tuning) -> Result<Self, Error> {
        if n == 0 || !n.is_power_of_two() {
            return Self::new(n);
        }
        let isa = Isa::detect();
        if let Some(kernel) = tuning.kernel(isa, n) {
            return Self::with_kernel_isa(n, kernel, isa);
        }
        if isa == Isa::Avx512
            && let Some(kernel) = tuning.kernel(Isa::Avx2, n)
        {
            return Self::with_kernel_isa(n, kernel, isa);
        }
        if Isa::Avx2Fma.is_available()
            && let Some(kernel) = tuning.kernel(Isa::Avx2Fma, n)
        {
            return Self::with_kernel_isa(n, kernel, Isa::Avx2Fma);
        }
        Self::with_kernel_isa(n, Kernel::default_for_isa(n, isa), isa)
    }

    /// Shortest length that `with_threads` runs on two or more threads (D46, D48, B32; 2^16 since D117).
    /// How many threads it needs there is `min_threads`.
    pub const THREADS_MIN_LEN: usize = 1 << 16;

    /// The fewest threads (two or more) with which `with_threads` runs a power-of-two length `n` as a
    /// two-phase transform, where that measured faster than the plain plan (D117, B71; D149, B98): 4 at 2^16,
    /// 5 at 2^17, 3 at 2^18, 2 from 2^19; `None` below `THREADS_MIN_LEN`, where threads never paid.
    pub const fn min_threads(n: usize) -> Option<usize> {
        if n >= 1 << 19 {
            Some(2)
        } else if n >= 1 << 18 {
            Some(3)
        } else if n >= 1 << 17 {
            Some(5)
        } else if n >= Self::THREADS_MIN_LEN {
            Some(4)
        } else {
            None
        }
    }

    /// Shortest and longest length that `with_threads(1)` runs as a two-phase transform on one
    /// thread (D48, B32): inside it the tiles stay in the cache and the transform is faster than the
    /// plain plan; above it the plain plan is faster (with the strips of this code).
    pub const SERIAL_TWO_PHASE_LEN: std::ops::RangeInclusive<usize> = (1 << 19)..=(1 << 22);

    /// Lengths that are not a power of two and run as a two-phase transform on one thread (D60,
    /// B46); `with_threads` makes that of a mixed-radix plan with any `threads >= 1`.
    pub const MIXED_TWO_PHASE_LEN: std::ops::RangeInclusive<usize> = ((1 << 19) + 1)..=16_000_000;

    /// The same plan as a two-phase transform on `threads` threads (`threads = 1` is one thread), where that
    /// is faster: for two or more threads where `threads >= min_threads(n)` (from `THREADS_MIN_LEN`), inside
    /// `SERIAL_TWO_PHASE_LEN` for one. Other lengths and counts, and `threads = 0`, stay on the plain plan.
    /// See `with_threads_from`.
    pub fn with_threads(self, threads: usize) -> Self {
        let pays = if !self.radices.is_empty() {
            Self::MIXED_TWO_PHASE_LEN.contains(&self.n)
        } else if threads == 1 {
            Self::SERIAL_TWO_PHASE_LEN.contains(&self.n)
        } else {
            Self::min_threads(self.n).is_some_and(|m| threads >= m)
        };
        if pays { self.with_threads_from(threads, 0) } else { self.with_threads_from(0, 0) }
    }

    /// The same plan as a two-phase transform on `threads` threads (at least 1), whatever the
    /// length (`with_threads` knows where it pays). Only a power-of-two length of at least 4 can:
    /// `N = R M` is split into `R` transforms of length `M` and `M` of length `R`, done in tiles
    /// that stay in the cache, with the class and instruction set of this plan, and the strips of
    /// each phase go to the threads (D48). The scratch buffer and the results keep their meaning
    /// (the results differ from the plain plan by rounding only). `min_len` is the shortest length
    /// that gets it. Otherwise the plan comes back as the plain plan.
    pub fn with_threads_from(mut self, threads: usize, min_len: usize) -> Self {
        if !self.radices.is_empty() {
            // a length that is not a power of two: one thread, whatever `threads` (D60)
            self.two_mixed = (threads >= 1 && self.n >= min_len && self.isa.has_plain_avx2())
                .then(|| two_mixed::TwoPhaseMixed::new(self.n).map(Box::new))
                .flatten();
            return self;
        }
        let possible = self.n >= 4
            && self.n.is_power_of_two()
            && self.radices.is_empty()
            && self.bluestein.is_none();
        self.threaded = (possible && threads >= 1 && self.n >= min_len)
            .then(|| Box::new(threads::TwoPhase::new(&self, threads)));
        self
    }

    /// Runs `f(0)` to `f(pieces - 1)`, on the kept threads of a two-phase plan (D109), otherwise each
    /// piece after the first on a thread of its own and the first on the calling thread.
    pub(crate) fn run_pieces(&self, pieces: usize, f: &(dyn Fn(usize) + Sync)) {
        match &self.threaded {
            Some(t) if pieces > 1 => t.run_pieces(pieces, f),
            _ if pieces <= 1 => (0..pieces).for_each(f),
            _ => std::thread::scope(|s| {
                for p in 1..pieces {
                    s.spawn(move || f(p));
                }
                f(0);
            }),
        }
    }

    /// The number of threads a call uses: 1 unless `with_threads` made a two-phase plan.
    pub fn threads(&self) -> usize {
        self.threaded.as_ref().map_or(1, |t| t.threads())
    }

    /// Whether the plan is a two-phase transform (on one or more threads) and not the plain plan.
    pub fn is_two_phase(&self) -> bool {
        self.threaded.is_some() || self.two_mixed.is_some()
    }

    /// Length of the scratch buffer that `process` needs: `len()`, or for a Bluestein plan (D45)
    /// twice the padded length. From `SCRATCH_PAD_MIN` values on it is `len() + SCRATCH_PAD` (D124):
    /// `process` then works in `len()` of them, placed so that the work space does not start on the
    /// data's 4 KB grid. A scratch buffer of exactly `len()` values is accepted too, as before.
    pub fn scratch_len(&self) -> usize {
        match &self.bluestein {
            Some(b) => b.scratch_len(),
            None if self.n >= Self::SCRATCH_PAD_MIN => self.n + Self::SCRATCH_PAD,
            None => self.n,
        }
    }

    /// The values that `scratch_len()` adds (D124): 1 KB, enough to move the work space anywhere in
    /// the window of `work_offset`.
    pub const SCRATCH_PAD: usize = 64;

    /// The shortest plan whose `scratch_len()` has the extra values (D124); at 1024 values they
    /// measured no gain (B77).
    pub const SCRATCH_PAD_MIN: usize = 2048;

    /// Whether `process` takes a scratch buffer of `len` values: `scratch_len()`, or `len()` for a
    /// plan that is not Bluestein (D124).
    pub(crate) fn scratch_fits(&self, len: usize) -> bool {
        len == self.scratch_len() || (self.bluestein.is_none() && len == self.n)
    }

    /// The `len()` values of `y` that the stages use as work space beside `x` (D124): with the extra
    /// values of `scratch_len()`, those that start 512 to 3584 bytes off the 4 KB grid of `x`;
    /// otherwise `y` itself.
    fn work<'a>(&self, x: &[Complex], y: &'a mut [Complex]) -> &'a mut [Complex] {
        if self.bluestein.is_some() || y.len() < self.n + Self::SCRATCH_PAD {
            return y;
        }
        let d = (y.as_ptr() as usize).wrapping_sub(x.as_ptr() as usize) % 4096;
        let o = if self.threaded.as_ref().is_some_and(|t| t.threads() > 1) { work_offset_line(d) } else { work_offset(d) };
        &mut y[o..o + self.n]
    }

    /// In-place transform of `x` with `scratch` as work space (both of length `len()`).
    pub fn process(
        &self,
        x: &mut [Complex],
        scratch: &mut [Complex],
        dir: Direction,
        scale: Scale,
    ) -> Result<(), Error> {
        if x.len() != self.n {
            return Err(Error::WrongBufferLength { expected: self.n, got: x.len() });
        }
        if !self.scratch_fits(scratch.len()) {
            return Err(Error::WrongBufferLength { expected: self.scratch_len(), got: scratch.len() });
        }
        let factor = match scale {
            Scale::None => None,
            Scale::Length => Some(1.0 / self.n as f64),
            Scale::Unitary => Some(1.0 / (self.n as f64).sqrt()),
        };
        let scratch = self.work(x, scratch);
        self.stockham(x, scratch, dir, factor);
        Ok(())
    }

    /// Out-of-place transform: `src` (length `len()`, not changed) to `x`, with `y` as work space
    /// (`scratch_len()` values). The first stage reads `src`, so no copy pass is needed (D56); the
    /// plans without such a stage (Bluestein, the straight-line lengths) copy first.
    pub(crate) fn process_from(&self, src: &[Complex], x: &mut [Complex], y: &mut [Complex], dir: Direction, scale: Scale) -> Result<(), Error> {
        for buf in [src, &*x] {
            if buf.len() != self.n {
                return Err(Error::WrongBufferLength { expected: self.n, got: buf.len() });
            }
        }
        if !self.scratch_fits(y.len()) {
            return Err(Error::WrongBufferLength { expected: self.scratch_len(), got: y.len() });
        }
        let y = self.work(x, y);
        let factor = match scale {
            Scale::None => None,
            Scale::Length => Some(1.0 / self.n as f64),
            Scale::Unitary => Some(1.0 / (self.n as f64).sqrt()),
        };
        let inverse = dir == Direction::Inverse;
        // the one-function transforms read `src` in their first stage (D139); `small_simd` is x86-64 only
        #[cfg(target_arch = "x86_64")]
        if self.small_simd && self.n >= 64 {
            self.small_simd(Some(src), x, inverse, factor);
            return Ok(());
        }
        if self.bluestein.is_some() || self.straight || self.small_simd || self.n < 4 {
            x.copy_from_slice(src);
            self.stockham(x, y, dir, factor);
        } else if let Some(t) = &self.threaded {
            t.run(&self.twiddle, Some(src), x, y, inverse, factor);
        } else if let Some(t) = &self.two_mixed {
            t.run(Some(src), x, y, inverse, factor);
        } else if !self.radices.is_empty() {
            self.stockham_mixed(x, y, inverse, factor, Some(src));
        } else {
            self.stockham_pow2(x, y, inverse, factor, self.n, Some(src));
        }
        Ok(())
    }

    /// Stockham autosort, decimation in frequency. Each stage of radix `r` splits the transform of
    /// length `n` with stride `s` into `r` of length `n/r` with stride `r*s`; the class (`Kernel`)
    /// sets the largest radix, and one smaller stage ends the run when `log2(N)` does not fit. The
    /// data moves between `x` and `y`, and no bit reversal is needed.
    ///
    /// `factor` is the scale: the last stage multiplies its outputs by it, so no separate pass
    /// over the data is needed. For `n = 1` there is no stage and the factor is 1.
    fn stockham(&self, x: &mut [Complex], y: &mut [Complex], dir: Direction, factor: Option<f64>) {
        let inverse = dir == Direction::Inverse;
        if let Some(b) = &self.bluestein {
            return b.run(x, y, inverse, factor);
        }
        if let Some(t) = &self.threaded {
            return t.run(&self.twiddle, None, x, y, inverse, factor);
        }
        if let Some(t) = &self.two_mixed {
            return t.run(None, x, y, inverse, factor);
        }
        if self.straight {
            return small::run(x, inverse, factor);
        }
        #[cfg(target_arch = "x86_64")]
        if self.small_simd {
            return self.small_simd(None, x, inverse, factor);
        }
        if !self.radices.is_empty() {
            return self.stockham_mixed(x, y, inverse, factor, None);
        }
        self.stockham_pow2(x, y, inverse, factor, self.n, None);
    }

    /// The power-of-two stages of the plan's class on the transform of length `top` with stride
    /// `n / top` inside the plan's length `n`: `top = n` is the plain transform, and a smaller `top`
    /// is `n / top` interleaved transforms of length `top` on `x` and `y` of `n` values (a tile of
    /// the two-phase transform, D48). The stage functions only need `n * s` to be the plan's length,
    /// which holds from `top` down.
    pub(crate) fn stockham_pow2(&self, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>, top: usize, mut ext: Option<&[Complex]>) {
        if self.kernel == Kernel::Dit4 {
            return self.stockham_dit4(x, y, inverse, factor, top, ext);
        }
        if self.kernel == Kernel::Dit8 {
            return self.stockham_dit8(x, y, inverse, factor, top, ext);
        }
        if self.kernel == Kernel::Dit16 {
            return self.stockham_dit16(x, y, inverse, factor, top, ext);
        }
        let radix = self.kernel.radix();
        let mut n = top;
        let mut s = self.n / top;
        let mut in_x = true; // where the current data is
        while n > 1 {
            // the last stage, with the data in `x`, runs in place there where it can, not into `y` and a
            // copy back (D136)
            if in_x && ext.is_none() && self.last_in_place(x, n, s, radix, inverse, factor) {
                return;
            }
            let (src, dst): (&[Complex], &mut [Complex]) =
                match (in_x, ext.take()) {
                    (true, Some(e)) => (e, &mut *y),
                    (true, None) => (&*x, &mut *y),
                    (false, _) => (&*y, &mut *x),
                };
            if n >= 16 && radix >= 16 {
                scaled!(factor.filter(|_| n == 16), self.radix16_stage_isa(src, dst, n, s, inverse));
                n /= 16;
                s *= 16;
            } else if n >= 8 && radix >= 8 {
                scaled!(factor.filter(|_| n == 8), self.radix8_stage_isa(src, dst, n, s, inverse));
                n /= 8;
                s *= 8;
            } else if n >= 8 {
                self.radix4_stage_isa(src, dst, n, s, inverse);
                n /= 4;
                s *= 4;
            } else if n == 4 {
                scaled!(factor, self.radix4_last_isa(src, dst, s, inverse));
                n = 1;
            } else {
                scaled!(factor, self.radix2(src, dst, s));
                n = 1;
            }
            in_x = !in_x;
        }
        if !in_x {
            x.copy_from_slice(y);
        }
    }

    /// The register transform of `avx2::small_dft` for the lengths 16 and 32 (D58), and the one-function
    /// transforms `avx2::dif8_64` for 64 and `avx2::dif16_128` for 128 (D138).
    #[cfg(target_arch = "x86_64")]
    /// With `src` (64 and 128 only, `process_from`), the input is read from it instead of `x` (D139).
    fn small_simd(&self, src: Option<&[Complex]>, x: &mut [Complex], inverse: bool, factor: Option<f64>) {
        debug_assert!(src.is_none_or(|s| s.len() == self.n) && (src.is_none() || self.n >= 64));
        macro_rules! go {
            ($m:ident) => {
                // SAFETY: a plan has `Isa::Avx2`, `Avx2Fma` or `Avx512` only if the CPU has the features; `sp`, if
                // given, is `src`, a slice of `n` values that the borrow rules keep apart from `x`.
                unsafe {
                    let sp = src.map(|s| s.as_ptr());
                    match (self.n, factor) {
                        (16, None) => avx2::$m::small_dft::<16, 4, 2, false>(x, &self.twiddle, inverse, 1.0),
                        (16, Some(k)) => avx2::$m::small_dft::<16, 4, 2, true>(x, &self.twiddle, inverse, k),
                        (32, None) => avx2::$m::small_dft::<32, 8, 4, false>(x, &self.twiddle, inverse, 1.0),
                        (32, Some(k)) => avx2::$m::small_dft::<32, 8, 4, true>(x, &self.twiddle, inverse, k),
                        (64, None) => avx2::$m::dif8_64::<false>(sp, x, &self.first, inverse, 1.0),
                        (64, Some(k)) => avx2::$m::dif8_64::<true>(sp, x, &self.first, inverse, k),
                        (128, None) => avx2::$m::dif16_128::<false>(sp, x, &self.first, inverse, 1.0),
                        (128, Some(k)) => avx2::$m::dif16_128::<true>(sp, x, &self.first, inverse, k),
                        _ => unreachable!("small_simd is set for 16, 32, 64 and 128 only"),
                    }
                }
            };
        }
        match self.isa {
            Isa::Avx2 => go!(plain),
            Isa::Avx512 => go!(evex),
            _ => go!(fused),
        }
    }

    /// Stockham autosort, decimation in frequency, with the mixed radices of the plan (D44).
    fn stockham_mixed(&self, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>, mut ext: Option<&[Complex]>) {
        let (mut n, mut s) = (self.n, 1);
        let mut in_x = true;
        let last = self.radices.len() - 1;
        for (i, &r) in self.radices.iter().enumerate() {
            let (src, dst): (&[Complex], &mut [Complex]) =
                match (in_x, ext.take()) {
                    (true, Some(e)) => (e, &mut *y),
                    (true, None) => (&*x, &mut *y),
                    (false, _) => (&*y, &mut *x),
                };
            match factor.filter(|_| i == last) {
                Some(k) => mixed::stage::<true>(src, dst, &self.twiddle, n, s, r, inverse, k, self.isa),
                None => mixed::stage::<false>(src, dst, &self.twiddle, n, s, r, inverse, 1.0, self.isa),
            }
            n /= r;
            s *= r;
            in_x = !in_x;
        }
        if !in_x {
            x.copy_from_slice(y);
        }
    }

    /// Stockham autosort, decimation in time, radix 4. Each stage is the transpose of the DIF
    /// stage with the same `n` and `s` (the DFT matrix is symmetric): the inputs of a butterfly are
    /// multiplied by the twiddle factors, then a 4-point DFT follows. The stages run in the reverse
    /// order of the DIF ones: from `n = 4` (or 2) with `s = N/n` up to `n = N` with `s = 1`.
    fn stockham_dit4(&self, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>, top: usize, mut ext: Option<&[Complex]>) {
        if top == 1 {
            return;
        }
        let mut n = if top.trailing_zeros() % 2 == 1 { 2 } else { 4 };
        let mut s = self.n / n;
        let mut in_x = true;
        while n <= top {
            let (src, dst): (&[Complex], &mut [Complex]) =
                match (in_x, ext.take()) {
                    (true, Some(e)) => (e, &mut *y),
                    (true, None) => (&*x, &mut *y),
                    (false, _) => (&*y, &mut *x),
                };
            let k = factor.filter(|_| n == top);
            match n {
                2 => scaled!(k, self.radix2(src, dst, s)),
                4 => scaled!(k, self.radix4_last_isa(src, dst, s, inverse)),
                _ => scaled!(k, self.dit4_stage_isa(src, dst, n, s, inverse)),
            }
            in_x = !in_x;
            n *= 4;
            s /= 4;
        }
        if !in_x {
            x.copy_from_slice(y);
        }
    }

    /// One radix-4 DIT stage with twiddles: `src` to `dst`, current length `n` (at least 8),
    /// stride `s`. Input `4p + k` is multiplied by `w^(kp)`, output `p + k n/4` is the DFT.
    #[inline(never)]
    fn dit4_stage<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        let m = n / 4;
        let step = self.n / n;
        for p in 0..m {
            let tw = |k: usize| {
                let w = self.twiddle[k * step];
                if inverse { w.conj() } else { w }
            };
            let (w1, w2, w3) = (tw(p), tw(2 * p), tw(3 * p));
            for q in 0..s {
                let a = src[q + s * (4 * p)];
                let b = src[q + s * (4 * p + 1)] * w1;
                let c = src[q + s * (4 * p + 2)] * w2;
                let d = src[q + s * (4 * p + 3)] * w3;
                let apc = a + c;
                let amc = a - c;
                let bpd = b + d;
                let bmd = b - d;
                // multiplication of `bmd` by -i (forward) or +i (inverse)
                let jbmd = if inverse {
                    Complex::new(-bmd.im, bmd.re)
                } else {
                    Complex::new(bmd.im, -bmd.re)
                };
                dst[q + s * p] = scale_if::<SCALE>(apc + bpd, k);
                dst[q + s * (p + m)] = scale_if::<SCALE>(amc + jbmd, k);
                dst[q + s * (p + 2 * m)] = scale_if::<SCALE>(apc - bpd, k);
                dst[q + s * (p + 3 * m)] = scale_if::<SCALE>(amc - jbmd, k);
            }
        }
    }

    /// Stockham autosort, decimation in time, radix 8: the transpose of the `Dif8` stages, run
    /// from the shortest sub-transform (`n` = 2, 4 or 8, by `log2(N) % 3`) up to `n = N`.
    fn stockham_dit8(&self, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>, top: usize, mut ext: Option<&[Complex]>) {
        if top == 1 {
            return;
        }
        let mut n = match top.trailing_zeros() % 3 {
            0 => 8,
            1 => 2,
            _ => 4,
        };
        let mut s = self.n / n;
        let mut in_x = true;
        while n <= top {
            let (src, dst): (&[Complex], &mut [Complex]) =
                match (in_x, ext.take()) {
                    (true, Some(e)) => (e, &mut *y),
                    (true, None) => (&*x, &mut *y),
                    (false, _) => (&*y, &mut *x),
                };
            let k = factor.filter(|_| n == top);
            match n {
                2 => scaled!(k, self.radix2(src, dst, s)),
                4 => scaled!(k, self.radix4_last_isa(src, dst, s, inverse)),
                _ => scaled!(k, self.dit8_stage_isa(src, dst, n, s, inverse)),
            }
            in_x = !in_x;
            n *= 8;
            s /= 8;
        }
        if !in_x {
            x.copy_from_slice(y);
        }
    }

    /// One radix-8 DIT stage: `src` to `dst`, current length `n` (a multiple of 8), stride `s`.
    /// Input `8p + r` is multiplied by `w^(rp)`, output `p + k n/8` is the 8-point DFT. Not tiled
    /// (D15). For `n = 8` all twiddle factors are 1.
    #[inline(never)]
    fn dit8_stage<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        let m = n / 8;
        let step = self.n / n;
        let r = std::f64::consts::FRAC_1_SQRT_2;
        // multiplication by -i (forward) or +i (inverse)
        let mj = |z: Complex| {
            if inverse { Complex::new(-z.im, z.re) } else { Complex::new(z.im, -z.re) }
        };
        let dft4 = |u: [Complex; 4]| {
            let (e, f) = (u[0] + u[2], u[0] - u[2]);
            let (g, h) = (u[1] + u[3], mj(u[1] - u[3]));
            [e + g, f + h, e - g, f - h]
        };
        for p in 0..m {
            for q in 0..s {
                let u: [Complex; 8] = std::array::from_fn(|k| {
                    let w = self.twiddle[k * p * step];
                    let w = if inverse { w.conj() } else { w };
                    src[q + s * (8 * p + k)] * w
                });
                let a = [u[0] + u[4], u[1] + u[5], u[2] + u[6], u[3] + u[7]];
                let d = [u[0] - u[4], u[1] - u[5], u[2] - u[6], u[3] - u[7]];
                let b = [d[0], (d[1] + mj(d[1])).scale(r), mj(d[2]), (mj(d[3]) - d[3]).scale(r)];
                let (even, odd) = (dft4(a), dft4(b));
                for j in 0..4 {
                    dst[q + s * (p + 2 * j * m)] = scale_if::<SCALE>(even[j], k);
                    dst[q + s * (p + (2 * j + 1) * m)] = scale_if::<SCALE>(odd[j], k);
                }
            }
        }
    }

    /// Stockham autosort, decimation in time, radix 16: the transpose of the `Dif16` stages, run
    /// from the shortest sub-transform (`n` = 2, 4, 8 or 16, by `log2(N) % 4`) up to `n = N`.
    fn stockham_dit16(&self, x: &mut [Complex], y: &mut [Complex], inverse: bool, factor: Option<f64>, top: usize, mut ext: Option<&[Complex]>) {
        if top == 1 {
            return;
        }
        let mut n = match top.trailing_zeros() % 4 {
            0 => 16,
            1 => 2,
            2 => 4,
            _ => 8,
        };
        let mut s = self.n / n;
        let mut in_x = true;
        while n <= top {
            let (src, dst): (&[Complex], &mut [Complex]) =
                match (in_x, ext.take()) {
                    (true, Some(e)) => (e, &mut *y),
                    (true, None) => (&*x, &mut *y),
                    (false, _) => (&*y, &mut *x),
                };
            let k = factor.filter(|_| n == top);
            match n {
                2 => scaled!(k, self.radix2(src, dst, s)),
                4 => scaled!(k, self.radix4_last_isa(src, dst, s, inverse)),
                8 => scaled!(k, self.dit8_stage_isa(src, dst, 8, s, inverse)),
                _ => scaled!(k, self.dit16_stage_isa(src, dst, n, s, inverse)),
            }
            in_x = !in_x;
            n *= 16;
            s /= 16;
        }
        if !in_x {
            x.copy_from_slice(y);
        }
    }

    /// One radix-16 DIT stage: `src` to `dst`, current length `n` (a multiple of 16), stride `s`.
    /// Input `16p + r` is multiplied by `w^(rp)`, output `p + k n/16` is the 16-point DFT (two
    /// 8-point DFTs, as in `radix16_stage`). Not tiled (D16). For `n = 16` all twiddles are 1.
    #[inline(never)]
    fn dit16_stage<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
        const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
        let m = n / 16;
        let step = self.n / n;
        let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
        let r = std::f64::consts::FRAC_1_SQRT_2;
        // multiplication by -i (forward) or +i (inverse)
        let mj = |z: Complex| {
            if inverse { Complex::new(-z.im, z.re) } else { Complex::new(z.im, -z.re) }
        };
        // multiplication by `cr + i * sg * ci`
        let mc = |z: Complex, cr: f64, ci: f64| {
            let ci = sg * ci;
            Complex::new(z.re * cr - z.im * ci, z.re * ci + z.im * cr)
        };
        let dft4 = |u: [Complex; 4]| {
            let (e, f) = (u[0] + u[2], u[0] - u[2]);
            let (g, h) = (u[1] + u[3], mj(u[1] - u[3]));
            [e + g, f + h, e - g, f - h]
        };
        let dft8 = |u: [Complex; 8]| {
            let a = [u[0] + u[4], u[1] + u[5], u[2] + u[6], u[3] + u[7]];
            let d = [u[0] - u[4], u[1] - u[5], u[2] - u[6], u[3] - u[7]];
            let b = [d[0], (d[1] + mj(d[1])).scale(r), mj(d[2]), (mj(d[3]) - d[3]).scale(r)];
            let (even, odd) = (dft4(a), dft4(b));
            [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
        };
        for p in 0..m {
            for q in 0..s {
                let u: [Complex; 16] = std::array::from_fn(|k| {
                    let w = self.twiddle[k * p * step];
                    let w = if inverse { w.conj() } else { w };
                    src[q + s * (16 * p + k)] * w
                });
                let a: [Complex; 8] = std::array::from_fn(|j| u[j] + u[j + 8]);
                let b: [Complex; 8] = std::array::from_fn(|j| {
                    let d = u[j] - u[j + 8];
                    // times exp(-+2 pi i j / 16)
                    match j {
                        0 => d,
                        1 => mc(d, C1, S1),
                        2 => (d + mj(d)).scale(r),
                        3 => mc(d, S1, C1),
                        4 => mj(d),
                        5 => mc(d, -S1, C1),
                        6 => (mj(d) - d).scale(r),
                        _ => mc(d, -C1, S1),
                    }
                });
                let (even, odd) = (dft8(a), dft8(b));
                for j in 0..8 {
                    dst[q + s * (p + 2 * j * m)] = scale_if::<SCALE>(even[j], k);
                    dst[q + s * (p + (2 * j + 1) * m)] = scale_if::<SCALE>(odd[j], k);
                }
            }
        }
    }

    /// One radix-16 DIF stage of the Stockham FFT: `src` to `dst`, current length `n`, stride `s`.
    /// The sixteen inputs are folded into two radix-8 butterflies: the sums `x[j] + x[j+8]` give
    /// the even outputs, the differences times `exp(-+2 pi i j / 16)` give the odd ones. Tiles of
    /// `TILE` butterflies, as in `radix8_stage`: the sixteen input streams are `N/16` elements
    /// apart, so the stage reads a pair of streams at a time.
    // The scalar stages with work arrays are `inline(never)`: there are two forms of each, with
    // and without the scale, and inlining them into the dispatch made short transforms slower
    // (D21).
    #[inline(never)]
    fn radix16_stage<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        const TILE: usize = 8;
        const C1: f64 = 0.923_879_532_511_286_7; // cos(pi/8)
        const S1: f64 = 0.382_683_432_365_089_8; // sin(pi/8)
        let step = self.n / n;
        let span = self.n / 16;
        let shift = s.trailing_zeros();
        let len = TILE.min(span);
        let sg = if inverse { 1.0 } else { -1.0 }; // sign of the exponent
        let r = std::f64::consts::FRAC_1_SQRT_2;
        // multiplication by -i (forward) or +i (inverse)
        let mj = |z: Complex| {
            if inverse { Complex::new(-z.im, z.re) } else { Complex::new(z.im, -z.re) }
        };
        // multiplication by `cr + i * sg * ci`
        let mc = |z: Complex, cr: f64, ci: f64| {
            let ci = sg * ci;
            Complex::new(z.re * cr - z.im * ci, z.re * ci + z.im * cr)
        };
        let dft4 = |u: [Complex; 4]| {
            let (e, f) = (u[0] + u[2], u[0] - u[2]);
            let (g, h) = (u[1] + u[3], mj(u[1] - u[3]));
            [e + g, f + h, e - g, f - h]
        };
        let dft8 = |u: [Complex; 8]| {
            let a = [u[0] + u[4], u[1] + u[5], u[2] + u[6], u[3] + u[7]];
            let d = [u[0] - u[4], u[1] - u[5], u[2] - u[6], u[3] - u[7]];
            let b = [d[0], (d[1] + mj(d[1])).scale(r), mj(d[2]), (mj(d[3]) - d[3]).scale(r)];
            let (even, odd) = (dft4(a), dft4(b));
            [even[0], odd[0], even[1], odd[1], even[2], odd[2], even[3], odd[3]]
        };
        let mut a = [[Complex::default(); TILE]; 8];
        let mut b = [[Complex::default(); TILE]; 8];
        for t0 in (0..span).step_by(len) {
            for j in 0..8 {
                let lo = &src[j * span + t0..j * span + t0 + len];
                let hi = &src[(j + 8) * span + t0..(j + 8) * span + t0 + len];
                for u in 0..len {
                    let (x, y) = (lo[u], hi[u]);
                    let d = x - y;
                    a[j][u] = x + y;
                    // times exp(-+2 pi i j / 16)
                    b[j][u] = match j {
                        0 => d,
                        1 => mc(d, C1, S1),
                        2 => (d + mj(d)).scale(r),
                        3 => mc(d, S1, C1),
                        4 => mj(d),
                        5 => mc(d, -S1, C1),
                        6 => (mj(d) - d).scale(r),
                        _ => mc(d, -C1, S1),
                    };
                }
            }
            for u in 0..len {
                let t = t0 + u;
                let (p, q) = (t >> shift, t & (s - 1));
                let even = dft8(std::array::from_fn(|j| a[j][u]));
                let odd = dft8(std::array::from_fn(|j| b[j][u]));
                let out = q + s * 16 * p;
                for i in 0..8 {
                    for (r, v) in [(2 * i, even[i]), (2 * i + 1, odd[i])] {
                        let w = self.twiddle[r * p * step];
                        let w = if inverse { w.conj() } else { w };
                        dst[out + s * r] = scale_if::<SCALE>(v * w, k);
                    }
                }
            }
        }
    }

    /// One radix-8 DIF stage of the Stockham FFT: `src` to `dst`, current length `n`, stride `s`.
    /// The eight inputs are folded into two radix-4 butterflies: the sums `x[j] + x[j+4]` give the
    /// even outputs, the differences times `exp(-+2 pi i j / 8)` give the odd ones.
    ///
    /// The eight input streams are `N/8` elements apart, a power of two, so they fall in the same
    /// cache sets. The stage therefore works on tiles of `TILE` elements: it reads a pair of
    /// streams at a time, and finishes a cache line before it goes to the next stream.
    #[inline(never)]
    fn radix8_stage<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        const TILE: usize = 8;
        let step = self.n / n;
        let span = self.n / 8; // distance of the input streams, and number of butterflies
        let shift = s.trailing_zeros(); // `s` is a power of two: p = t >> shift, q = t & (s - 1)
        let len = TILE.min(span);
        // multiplication by -i (forward) or +i (inverse)
        let mj = |z: Complex| {
            if inverse { Complex::new(-z.im, z.re) } else { Complex::new(z.im, -z.re) }
        };
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let dft4 = |u: [Complex; 4]| {
            let (e, f) = (u[0] + u[2], u[0] - u[2]);
            let (g, h) = (u[1] + u[3], mj(u[1] - u[3]));
            [e + g, f + h, e - g, f - h]
        };
        let mut a = [[Complex::default(); TILE]; 4];
        let mut b = [[Complex::default(); TILE]; 4];
        for t0 in (0..span).step_by(len) {
            for j in 0..4 {
                let lo = &src[j * span + t0..j * span + t0 + len];
                let hi = &src[(j + 4) * span + t0..(j + 4) * span + t0 + len];
                for u in 0..len {
                    let (x, y) = (lo[u], hi[u]);
                    let d = x - y;
                    a[j][u] = x + y;
                    // times exp(-+2 pi i j / 8): 1, (1 -+ i)/sqrt 2, -+i, (-1 -+ i)/sqrt 2
                    b[j][u] = match j {
                        0 => d,
                        1 => (d + mj(d)).scale(r),
                        2 => mj(d),
                        _ => (mj(d) - d).scale(r),
                    };
                }
            }
            for u in 0..len {
                let t = t0 + u;
                let (p, q) = (t >> shift, t & (s - 1));
                let (even, odd) = (dft4([a[0][u], a[1][u], a[2][u], a[3][u]]),
                                   dft4([b[0][u], b[1][u], b[2][u], b[3][u]]));
                let out = q + s * 8 * p;
                for i in 0..4 {
                    for (r, v) in [(2 * i, even[i]), (2 * i + 1, odd[i])] {
                        let w = self.twiddle[r * p * step];
                        let w = if inverse { w.conj() } else { w };
                        dst[out + s * r] = scale_if::<SCALE>(v * w, k);
                    }
                }
            }
        }
    }

    /// `radix4_stage` in the instruction set of the plan: the first stage (`s = 1`) and the later
    /// ones have their own AVX2 forms.
    fn radix4_stage_isa(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, radix4_stage(src, dst, &self.twiddle, n, s, inverse));
            avx2_stage!(self, s == 1, radix4_first(src, dst, &self.twiddle, inverse));
            avx2_stage!(self, s > 1, radix4_stage(src, dst, &self.twiddle, n, s, inverse));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, radix4_stage(src, dst, &self.twiddle, n, s, inverse));
        self.radix4_stage(src, dst, n, s, inverse);
    }

    /// `radix8_stage` in the instruction set of the plan, when it has a form for this length.
    fn radix8_stage_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, radix8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, n == 8 && s >= 2, radix8_last::<SCALE>(src, dst, s, inverse, k));
            avx2_stage!(self, s == 1 && !SCALE && self.n >= 16 && n == self.n, radix8_first(src, dst, &self.twiddle, &self.first, inverse));
            avx512_stage!(self, s >= 4 && n >= 16, radix8_mid::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, s >= 4 && n >= 16, radix8_mid::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, self.n >= 16, radix8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, radix8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        self.radix8_stage::<SCALE>(src, dst, n, s, inverse, k);
    }

    /// `radix16_stage` in the instruction set of the plan, when it has a form for this stride.
    fn radix16_stage_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, radix16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, n == 16 && s >= 2, radix16_last::<SCALE>(src, dst, s, inverse, k));
            avx2_stage!(self, s == 1 && !SCALE && self.n >= 32 && n == self.n, radix16_first(src, dst, &self.twiddle, &self.first, inverse));
            // the plain loop while the 16 input streams are less than 4 KB apart (`self.n / 16 < 256` values);
            // further apart they meet in the same sets of the L1 cache, which the tiles of `radix16_stage` absorb (D144)
            avx2_stage!(self, s >= 2 && n > 16 && self.n < 4096, radix16_mid::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, s >= 2, radix16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, radix16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        self.radix16_stage::<SCALE>(src, dst, n, s, inverse, k);
    }

    /// `dit16_stage` in the instruction set of the plan, when it has a form for this length.
    fn dit16_stage_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, dit16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, self.n >= 32, dit16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, dit16_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        self.dit16_stage::<SCALE>(src, dst, n, s, inverse, k);
    }

    /// `dit8_stage` in the instruction set of the plan, when it has a form for this length.
    fn dit8_stage_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, dit8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, self.n >= 16, dit8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, dit8_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        self.dit8_stage::<SCALE>(src, dst, n, s, inverse, k);
    }

    /// `dit4_stage` in the instruction set of the plan.
    fn dit4_stage_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, dit4_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
            avx2_stage!(self, n >= 8, dit4_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, dit4_stage::<SCALE>(src, dst, &self.twiddle, n, s, inverse, k));
        self.dit4_stage::<SCALE>(src, dst, n, s, inverse, k);
    }

    /// `radix4_last` in the instruction set of the plan.
    fn radix4_last_isa<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], s: usize, inverse: bool, k: f64) {
        #[cfg(target_arch = "x86_64")]
        {
            sse2_stage!(self, true, radix4_last::<SCALE>(src, dst, s, inverse, k));
            avx2_stage!(self, s >= 2, radix4_last::<SCALE>(src, dst, s, inverse, k));
        }
        #[cfg(target_arch = "aarch64")]
        neon_stage!(self, true, radix4_last::<SCALE>(src, dst, s, inverse, k));
        self.radix4_last::<SCALE>(src, dst, s, inverse, k);
    }

    /// The last stage of `stockham_pow2` (current length `n` with `n / radix-of-the-stage = 1`, stride `s`)
    /// in place in `x`, where it has such a form (D136): the radix-2 stage, and with AVX2 the radix-4
    /// and radix-8 last stages for `s >= 2`. Returns `false`, having done nothing, for any other stage
    /// (a stage that is not the last, the radix-16 last stage, whose odd half reads its inputs again
    /// after the even half has stored, and the radix-4 and radix-8 last stages of the other sets).
    fn last_in_place(&self, x: &mut [Complex], n: usize, s: usize, radix: usize, inverse: bool, factor: Option<f64>) -> bool {
        #[cfg(not(target_arch = "x86_64"))]
        let _ = (radix, inverse); // used by the AVX2 forms only
        match n {
            2 => {
                scaled!(factor, self.radix2_in_place(x, s));
                true
            }
            #[cfg(target_arch = "x86_64")]
            // `n = 4` is always the radix-4 last stage; `n = 8` is the radix-8 one with radix 8 or 16
            4 | 8 if s >= 2 && (n == 4 || radix >= 8) => {
                macro_rules! go {
                    ($m:ident) => {
                        // SAFETY: a plan has `Isa::Avx2`, `Avx2Fma` or `Avx512` only if `with_kernel_isa`
                        // found the CPU features of that instruction set.
                        unsafe {
                            match (n, factor) {
                                (4, None) => avx2::$m::radix4_last_in_place::<false>(x, s, inverse, 1.0),
                                (4, Some(k)) => avx2::$m::radix4_last_in_place::<true>(x, s, inverse, k),
                                (_, None) => avx2::$m::radix8_last_in_place::<false>(x, s, inverse, 1.0),
                                (_, Some(k)) => avx2::$m::radix8_last_in_place::<true>(x, s, inverse, k),
                            }
                        }
                    };
                }
                match self.isa {
                    Isa::Avx2 => go!(plain),
                    Isa::Avx2Fma => go!(fused),
                    Isa::Avx512 => go!(evex),
                    Isa::Scalar | Isa::Sse2 | Isa::Neon => return false,
                }
                true
            }
            _ => false,
        }
    }

    /// `radix2` in place in `x` (D136): the same arithmetic, `x[q]` and `x[q + s]` read before written.
    fn radix2_in_place<const SCALE: bool>(&self, x: &mut [Complex], s: usize, k: f64) {
        #[cfg(target_arch = "x86_64")]
        avx2_stage!(self, s >= 2 && s.is_multiple_of(2), radix2_last_in_place::<SCALE>(x, s, k)); // D140
        let (lo, hi) = x[..2 * s].split_at_mut(s);
        for (a, b) in lo.iter_mut().zip(hi) {
            let (u, v) = (*a, *b);
            *a = scale_if::<SCALE>(u + v, k);
            *b = scale_if::<SCALE>(u - v, k);
        }
    }

    /// A radix-2 stage with `n = 2`, where the only twiddle factor is 1: the last stage of a
    /// `Dif` class or the first one of a `Dit` class, when `log2(N)` leaves a remainder of 1.
    fn radix2<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], s: usize, k: f64) {
        #[cfg(target_arch = "x86_64")]
        avx2_stage!(self, s >= 2 && s.is_multiple_of(2), radix2_last::<SCALE>(src, dst, s, k)); // D140
        for q in 0..s {
            let (a, b) = (src[q], src[q + s]);
            dst[q] = scale_if::<SCALE>(a + b, k);
            dst[q + s] = scale_if::<SCALE>(a - b, k);
        }
    }

    /// One radix-4 DIF stage of the Stockham FFT with twiddles: `src` to `dst`, current length
    /// `n` (at least 8), stride `s`. Used by the `Dif4` class; the last stage, with `n = 4`, is
    /// `radix4_last`.
    fn radix4_stage(&self, src: &[Complex], dst: &mut [Complex], n: usize, s: usize, inverse: bool) {
        let m = n / 4;
        let step = self.n / n; // twiddle index of `exp(-2 pi i / n)`
        for p in 0..m {
            let tw = |k: usize| {
                let w = self.twiddle[k * step];
                if inverse { w.conj() } else { w }
            };
            let (w1, w2, w3) = (tw(p), tw(2 * p), tw(3 * p));
            for q in 0..s {
                let a = src[q + s * p];
                let b = src[q + s * (p + m)];
                let c = src[q + s * (p + 2 * m)];
                let d = src[q + s * (p + 3 * m)];
                let apc = a + c;
                let amc = a - c;
                let bpd = b + d;
                let bmd = b - d;
                // multiplication of `bmd` by -i (forward) or +i (inverse)
                let jbmd = if inverse {
                    Complex::new(-bmd.im, bmd.re)
                } else {
                    Complex::new(bmd.im, -bmd.re)
                };
                dst[q + s * (4 * p)] = apc + bpd;
                dst[q + s * (4 * p + 1)] = (amc + jbmd) * w1;
                dst[q + s * (4 * p + 2)] = (apc - bpd) * w2;
                dst[q + s * (4 * p + 3)] = (amc - jbmd) * w3;
            }
        }
    }

    /// The last stage when `log2(N)` leaves a remainder of 2: radix 4 with `n = 4`, so `p = 0` and
    /// all three twiddle factors are 1. `s = N/4` is the stride.
    fn radix4_last<const SCALE: bool>(&self, src: &[Complex], dst: &mut [Complex], s: usize, inverse: bool, k: f64) {
        for q in 0..s {
            let a = src[q];
            let b = src[q + s];
            let c = src[q + 2 * s];
            let d = src[q + 3 * s];
            let apc = a + c;
            let amc = a - c;
            let bpd = b + d;
            let bmd = b - d;
            // multiplication of `bmd` by -i (forward) or +i (inverse)
            let jbmd = if inverse {
                Complex::new(-bmd.im, bmd.re)
            } else {
                Complex::new(bmd.im, -bmd.re)
            };
            dst[q] = scale_if::<SCALE>(apc + bpd, k);
            dst[q + s] = scale_if::<SCALE>(amc + jbmd, k);
            dst[q + 2 * s] = scale_if::<SCALE>(apc - bpd, k);
            dst[q + 3 * s] = scale_if::<SCALE>(amc - jbmd, k);
        }
    }

    fn run_alloc(&self, x: &mut [Complex], dir: Direction, scale: Scale) {
        let mut scratch = vec![Complex::default(); self.scratch_len()];
        self.process(x, &mut scratch, dir, scale).expect("buffer length");
    }

    // The names of the C++ library. The `_alloc` versions allocate the scratch buffer on each
    // call; use `process` to reuse one.

    /// Forward, scaled by 1/N (like `OTFFT::ComplexFFT::fwd`).
    pub fn fwd_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Forward, Scale::Length);
    }
    /// Forward, no scale.
    pub fn fwd0_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Forward, Scale::None);
    }
    /// Forward, scaled by 1/sqrt(N).
    pub fn fwdu_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Forward, Scale::Unitary);
    }
    /// Inverse, no scale (so `inv(fwd(x)) == x`).
    pub fn inv_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Inverse, Scale::None);
    }
    /// Inverse, scaled by 1/sqrt(N).
    pub fn invu_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Inverse, Scale::Unitary);
    }
    /// Inverse, scaled by 1/N.
    pub fn invn_alloc(&self, x: &mut [Complex]) {
        self.run_alloc(x, Direction::Inverse, Scale::Length);
    }
}


/// The offset, in values, at which the work space starts in a scratch buffer whose start lies `d` bytes
/// (modulo 4096) after the data (D124): 0 if `d` is 512 to 3584, otherwise the fewest values that move it
/// to 512 (at most `SCRATCH_PAD`). Two buffers whose rows share the low 12 bits of their addresses make
/// the loads of a stage wait for its stores to unrelated addresses (4K aliasing).
fn work_offset(d: usize) -> usize {
    if (512..=3584).contains(&d) { 0 } else { ((512 + 4096 - d) % 4096).div_ceil(16) }
}

/// `work_offset` for a two-phase plan on several threads (D148): the fewest values that put the work space
/// 512 to 3584 bytes off the 4 KB grid of the data and at the same place in a 64-byte line, so that a strip
/// whose rows of one buffer start on a line starts the rows of the other on one too; `work_offset(d)` when
/// `d` is not a multiple of 16, where no such offset exists.
fn work_offset_line(d: usize) -> usize {
    (0..=ComplexFft::SCRATCH_PAD).find(|o| {
        let moved = (d + 16 * o) % 4096;
        (512..=3584).contains(&moved) && moved.is_multiple_of(64)
    }).unwrap_or_else(|| work_offset(d))
}

#[cfg(test)]
mod tests {

    /// D148: on several threads the work space is also on the data's place in a 64-byte line.
    #[test]
    fn the_line_work_offset_keeps_the_place_in_the_line() {
        for d in (0..4096).step_by(8) {
            let o = super::work_offset_line(d);
            assert!(o <= super::ComplexFft::SCRATCH_PAD, "d={d} o={o}");
            let moved = (d + 16 * o) % 4096;
            assert!((512..=3584).contains(&moved), "d={d} o={o} moved={moved}");
            if d.is_multiple_of(16) {
                assert_eq!(moved % 64, 0, "d={d} o={o}");
            }
        }
    }

    /// D124: the work space starts 512 to 3584 bytes off the data's 4 KB grid, within the extra values.
    #[test]
    fn the_work_offset_moves_the_scratch_off_the_4k_grid() {
        for d in (0..4096).step_by(8) {
            let o = super::work_offset(d);
            assert!(o <= super::ComplexFft::SCRATCH_PAD, "d={d} o={o}");
            let moved = (d + 16 * o) % 4096;
            assert!((512..=3584).contains(&moved), "d={d} o={o} moved={moved}");
            if (512..=3584).contains(&d) {
                assert_eq!(o, 0, "d={d}");
            }
        }
    }

    /// D119, D120, D135: the table of the first stage is filled for a `Dif8` plan with AVX2 from 16 and a
    /// `Dif16` plan from 32, to `FIRST_TABLE_MAX`; it holds `exp(-2 pi i r t / n)` at
    /// `(r - 1) (n / R + FIRST_PAD) + t` (`R` the radix) and is empty otherwise.
    #[test]
    fn the_first_stage_table_is_filled_where_its_stage_runs() {
        for isa in [Isa::Avx2, Isa::Avx2Fma, Isa::Avx512, Isa::Sse2, Isa::Scalar].into_iter().filter(|i| i.is_available()) {
            for log2 in 3..=17 {
                let n = 1usize << log2;
                for kernel in [Kernel::Dif4, Kernel::Dif8, Kernel::Dif16, Kernel::Dit8, Kernel::Dit16] {
                    let plan = ComplexFft::with_kernel_isa(n, kernel, isa).unwrap();
                    let avx2 = isa.has_avx2_stages() && n <= ComplexFft::FIRST_TABLE_MAX;
                    let radix = match kernel {
                        Kernel::Dif8 if avx2 && n >= 16 => 8,
                        Kernel::Dif16 if avx2 && n >= 32 => 16,
                        _ => 0,
                    };
                    let row = n.checked_div(radix).map_or(0, |span| span + ComplexFft::FIRST_PAD);
                    let want = radix.saturating_sub(1) * row;
                    assert_eq!(plan.first.len(), want, "{kernel:?} {isa:?} 2^{log2}");
                    for (i, w) in plan.first.iter().enumerate() {
                        let (r, t) = (i / row + 1, i % row);
                        if t < n / radix {
                            assert_eq!(*w, plan.twiddle[r * t]);
                        }
                    }
                }
            }
        }
    }
    use super::*;

    /// `detect` takes the best set that the CPU has (D40): the choice for the four combinations of
    /// AVX2 and SSE2, so that the CPU without AVX2 is tested on a machine that has it.
    #[test]
    fn detect_chooses_avx512_then_avx2_then_sse2_then_scalar() {
        assert_eq!(Isa::choose(true, true, true), Isa::Avx512);
        assert_eq!(Isa::choose(true, false, true), Isa::Sse2, "AVX-512 without AVX2 is not the set");
        assert_eq!(Isa::choose(false, true, true), Isa::Avx2);
        assert_eq!(Isa::choose(false, true, false), Isa::Avx2);
        assert_eq!(Isa::choose(false, false, true), Isa::Sse2);
        assert_eq!(Isa::choose(false, false, false), Isa::Scalar);
    }

    /// `process_from` gives the bits of `process` on a copy, leaves the source alone, and does not
    /// read `x`, for every class and instruction set, a mixed-radix plan, Bluestein, the straight-line
    /// lengths and the two-phase plan; forward with scale and inverse.
    #[test]
    fn process_from_equals_process_on_a_copy() {
        let mut plans = Vec::new();
        for &isa in Isa::ALL.iter().filter(|i| i.is_available()) {
            for &kernel in Kernel::ALL {
                for n in [1usize, 2, 4, 8, 16, 32, 64, 128, 512, 2048] {
                    plans.push(ComplexFft::with_kernel_isa(n, kernel, isa).unwrap());
                }
            }
        }
        for n in [3usize, 12, 60, 105, 360, 17, 101, 4, 8, 16, 32, 1 << 12] {
            plans.push(ComplexFft::new(n).unwrap());
        }
        plans.push(ComplexFft::new(1 << 12).unwrap().with_threads_from(2, 0));
        plans.push(ComplexFft::new(1 << 13).unwrap().with_threads_from(1, 0));
        for plan in plans {
            let n = plan.len();
            let src: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos() - 0.3)).collect();
            for (dir, scale) in [(Direction::Forward, Scale::Length), (Direction::Inverse, Scale::None)] {
                let mut expected = src.clone();
                let mut work = vec![Complex::default(); plan.scratch_len()];
                plan.process(&mut expected, &mut work, dir, scale).unwrap();
                let mut got = vec![Complex::new(f64::NAN, f64::NAN); n]; // garbage: must not be read
                plan.process_from(&src, &mut got, &mut work, dir, scale).unwrap();
                assert!(
                    got.iter().zip(&expected).all(|(a, b)| a.re.to_bits() == b.re.to_bits() && a.im.to_bits() == b.im.to_bits()),
                    "n = {n}, kernel {:?}, isa {:?}, threads {}",
                    plan.kernel(),
                    plan.isa(),
                    plan.threads()
                );
                let again: Vec<Complex> = (0..n).map(|i| Complex::new((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos() - 0.3)).collect();
                assert_eq!(src, again);
            }
        }
    }
}
