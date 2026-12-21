//! The measuring code, the machine summary and the profile file of the benchmark app
//! (`docs/spec/benchui.md`). No window here: the app and its command line use this crate.

pub mod cpp;
pub mod csv;
pub mod custom;
pub mod fetch;
pub mod fftw;
pub mod kpi;
pub mod machine;
pub mod power;
/// The measuring method, shared with `benches/four_way.rs` (D85).
pub use otfft_bench_measure as measure;
pub mod profile;
pub mod run;
pub mod sched;
pub mod share;
pub mod spectrum;
pub mod tuning;
