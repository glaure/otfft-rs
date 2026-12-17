//! The measuring code, the machine summary and the profile file of the benchmark app
//! (`docs/spec/benchui.md`). No window here: the app and its command line use this crate.

pub mod cpp;
pub mod custom;
pub mod fetch;
pub mod fftw;
pub mod machine;
pub mod measure;
pub mod profile;
pub mod run;
pub mod sched;
pub mod share;
