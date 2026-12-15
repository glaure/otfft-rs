//! Minimal binding to the system FFTW 3 (double precision, one dimension, one thread), for the
//! benchmark and its test only. The library does not use it (D11).
//!
//! Build with `--features fftw`; the linker needs `libfftw3` (Debian/Ubuntu: `libfftw3-dev`).

use std::ffi::{c_int, c_uint, c_void};
use std::sync::Mutex;

/// FFTW's planner (making and destroying plans) is not thread-safe; `fftw_execute`
/// is. Tests run in parallel threads, so every planner call takes this lock.
static PLANNER: Mutex<()> = Mutex::new(());

#[link(name = "fftw3")]
unsafe extern "C" {
    fn fftw_malloc(n: usize) -> *mut c_void;
    fn fftw_free(p: *mut c_void);
    fn fftw_plan_dft_1d(
        n: c_int,
        input: *mut f64,
        output: *mut f64,
        sign: c_int,
        flags: c_uint,
    ) -> *mut c_void;
    fn fftw_plan_dft_r2c_1d(n: c_int, input: *mut f64, output: *mut f64, flags: c_uint) -> *mut c_void;
    fn fftw_execute(plan: *mut c_void);
    fn fftw_destroy_plan(plan: *mut c_void);
}

const FFTW_FORWARD: c_int = -1;
const FFTW_MEASURE: c_uint = 0;
const FFTW_ESTIMATE: c_uint = 1 << 6;

/// How FFTW plans: `Measure` times real transforms (slow planning), `Estimate` uses a heuristic.
#[derive(Clone, Copy, Debug)]
pub enum Planning {
    Measure,
    Estimate,
}

/// An out-of-place forward complex plan of length `n`, with the two buffers it works on.
///
/// Invariant (what makes the `unsafe` blocks sound): `input` and `output` come from `fftw_malloc`
/// with room for `2 * n` doubles (`n` complex numbers, `re` then `im`, the layout of
/// `fftw_complex`), are not freed before `plan` is destroyed, and are only reached through
/// `&mut self` or `&self` of this struct, so no slice borrowed from them outlives it. `plan` was
/// made for exactly these two buffers and this `n`, so `fftw_execute` touches nothing else.
pub struct FftwPlan {
    n: usize,
    plan: *mut c_void,
    input: *mut f64,
    output: *mut f64,
}

impl FftwPlan {
    /// Plan for length `n`. FFTW overwrites the buffers while it plans with `Measure`, so the
    /// input is set afterwards with `set_input`. The planning time is not limited, as in the C++
    /// benchmark: with a limit of 10 s FFTW ends with a slow plan at 2^22.
    pub fn new(n: usize, planning: Planning) -> Self {
        let flags = match planning {
            Planning::Measure => FFTW_MEASURE,
            Planning::Estimate => FFTW_ESTIMATE,
        };
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the allocations are checked for null, the sizes are `2 * n` doubles, and the
        // plan gets the same pointers and `n` (see the invariant on the struct). The planner lock
        // is held.
        unsafe {
            let bytes = 2 * n * size_of::<f64>();
            let input = fftw_malloc(bytes) as *mut f64;
            let output = fftw_malloc(bytes) as *mut f64;
            assert!(!input.is_null() && !output.is_null(), "fftw_malloc failed for n={n}");
            let plan = fftw_plan_dft_1d(n as c_int, input, output, FFTW_FORWARD, flags);
            assert!(!plan.is_null(), "FFTW could not plan n={n}");
            FftwPlan { n, plan, input, output }
        }
    }

    /// Copy `re`/`im` pairs into the input buffer.
    pub fn set_input(&mut self, values: impl Iterator<Item = (f64, f64)>) {
        // SAFETY: `input` holds `2 * n` doubles (struct invariant) and `&mut self` is unique.
        let buf = unsafe { std::slice::from_raw_parts_mut(self.input, 2 * self.n) };
        let mut count = 0;
        for (i, (re, im)) in values.enumerate() {
            buf[2 * i] = re;
            buf[2 * i + 1] = im;
            count += 1;
        }
        assert_eq!(count, self.n, "set_input needs exactly n values");
    }

    /// Copy `n` pairs into the input buffer in one block, as a benchmark does before each run
    /// (`set_input` goes value by value and would dominate the time).
    pub fn copy_input(&mut self, values: &[[f64; 2]]) {
        assert_eq!(values.len(), self.n, "copy_input needs exactly n values");
        // SAFETY: `input` holds `n` pairs of doubles with the layout and alignment of `[f64; 2]`
        // (struct invariant) and `&mut self` is unique.
        let buf = unsafe { std::slice::from_raw_parts_mut(self.input as *mut [f64; 2], self.n) };
        buf.copy_from_slice(values);
    }

    /// Run the transform: input buffer to output buffer, forward, no scaling.
    pub fn execute(&mut self) {
        // SAFETY: the plan belongs to these buffers (struct invariant); `&mut self` rules out a
        // concurrent read of the output.
        unsafe { fftw_execute(self.plan) }
    }

    /// The result of the last `execute` as `(re, im)` pairs.
    pub fn output(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        // SAFETY: `output` holds `n` complex numbers, that is `n` pairs of doubles with the layout
        // and alignment of `[f64; 2]` (struct invariant); the borrow of `&self` keeps the buffer
        // alive and unchanged while the iterator exists.
        let buf = unsafe { std::slice::from_raw_parts(self.output as *const [f64; 2], self.n) };
        buf.iter().map(|c| (c[0], c[1]))
    }
}

impl Drop for FftwPlan {
    fn drop(&mut self) {
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: each pointer is destroyed or freed once, the plan before the buffers it uses.
        // The planner lock is held.
        unsafe {
            fftw_destroy_plan(self.plan);
            fftw_free(self.input as *mut c_void);
            fftw_free(self.output as *mut c_void);
        }
    }
}

/// An out-of-place forward real-to-complex plan of length `n`: `n` real values to `n / 2 + 1` bins
/// (`fftw_plan_dft_r2c_1d`), for the four-way benchmark.
///
/// Invariant: as `FftwPlan`: `input` has room for `n` doubles and `output` for `2 * (n / 2 + 1)`
/// doubles, both from `fftw_malloc`, freed after the plan is destroyed, and reached only through
/// this struct.
#[allow(dead_code)]
pub struct FftwReal {
    n: usize,
    plan: *mut c_void,
    input: *mut f64,
    output: *mut f64,
}

#[allow(dead_code)]
impl FftwReal {
    pub fn new(n: usize, planning: Planning) -> Self {
        let flags = match planning {
            Planning::Measure => FFTW_MEASURE,
            Planning::Estimate => FFTW_ESTIMATE,
        };
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the sizes are `n` and `2 * (n / 2 + 1)` doubles (struct invariant), the pointers
        // are checked for null and the plan gets these pointers and `n`; the planner lock is held.
        unsafe {
            let input = fftw_malloc(n * size_of::<f64>()) as *mut f64;
            let output = fftw_malloc(2 * (n / 2 + 1) * size_of::<f64>()) as *mut f64;
            assert!(!input.is_null() && !output.is_null(), "fftw_malloc failed for n={n}");
            let plan = fftw_plan_dft_r2c_1d(n as c_int, input, output, flags);
            assert!(!plan.is_null(), "FFTW could not plan the real transform n={n}");
            FftwReal { n, plan, input, output }
        }
    }

    /// Copy the `n` real values into the input buffer.
    pub fn copy_input(&mut self, values: &[f64]) {
        assert_eq!(values.len(), self.n, "copy_input needs exactly n values");
        // SAFETY: `input` holds `n` doubles (struct invariant) and `&mut self` is unique.
        unsafe { std::slice::from_raw_parts_mut(self.input, self.n) }.copy_from_slice(values);
    }

    pub fn execute(&mut self) {
        // SAFETY: the plan belongs to these buffers (struct invariant).
        unsafe { fftw_execute(self.plan) }
    }

    /// The `n / 2 + 1` bins of the last `execute` as `(re, im)` pairs.
    pub fn output(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        // SAFETY: `output` holds `n / 2 + 1` complex numbers (struct invariant); the borrow of
        // `&self` keeps it alive and unchanged.
        let buf = unsafe { std::slice::from_raw_parts(self.output as *const [f64; 2], self.n / 2 + 1) };
        buf.iter().map(|c| (c[0], c[1]))
    }
}

impl Drop for FftwReal {
    fn drop(&mut self) {
        let _planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: each pointer is destroyed or freed once, the plan before the buffers it uses.
        unsafe {
            fftw_destroy_plan(self.plan);
            fftw_free(self.input as *mut c_void);
            fftw_free(self.output as *mut c_void);
        }
    }
}
