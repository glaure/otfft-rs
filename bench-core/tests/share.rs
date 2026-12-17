//! UI-12: the file name, the subject and the mailto link of a profile.

use otfft_bench_core::profile::Profile;
use otfft_bench_core::run::{Options, Preset, complex_jobs, run};
use otfft_bench_core::share::*;
use std::sync::atomic::AtomicBool;

fn quick() -> Options {
    Options { sample_seconds: 0.0005, pin_and_raise: true, cpp: None, fftw: None }
}

fn profile() -> Profile {
    let mut p = run(Preset::Quick, &complex_jobs(&[16]), &quick(), &AtomicBool::new(false), &mut |_| {});
    p.machine.cpu_brand = "Intel(R) Core(TM) Ultra 7 268V".to_string();
    p
}

#[test]
fn the_file_name_has_the_cpu_and_the_date_and_no_odd_characters() {
    let p = profile();
    assert_eq!(file_name(&p, "2026-12-17"), "otfft-profile-Intel-R-Core-TM-Ultra-7-268V-2026-12-17.json");
    assert_eq!(slug("  a/b\\c:d  "), "a-b-c-d");
}

#[test]
fn the_subject_names_cpu_system_and_version() {
    let s = mail_subject(&profile());
    assert!(s.starts_with("otfft-rs profile: Intel(R) Core(TM) Ultra 7 268V, "), "{s}");
    assert!(s.ends_with(", otfft-rs 0.0.1"), "{s}");
}

#[test]
fn the_mailto_link_is_encoded_and_the_body_has_no_profile_data() {
    let p = profile();
    let name = file_name(&p, "2026-12-17");
    let url = mailto("profiles@example.org", &mail_subject(&p), &mail_body(&name));
    assert!(url.starts_with("mailto:profiles@example.org?subject=otfft-rs%20profile%3A%20Intel%28R%29"), "{url}");
    assert!(!url.contains(' ') && !url.contains('('), "{url}");
    assert!(!mail_body(&name).contains(&p.machine.cpu_brand));
    assert_eq!(percent_encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
}

#[test]
fn dates_come_out_right() {
    assert_eq!(date_from_days(0), "1970-01-01");
    assert_eq!(date_from_days(20_439), "2025-12-17");
    assert_eq!(date_from_days(11_016), "2000-02-29");
    assert_eq!(today().len(), 10);
}

#[test]
fn an_empty_profile_address_is_none() {
    // the release workflow sets the variable to "" when the repository has none; a test build has none either way
    assert!(profile_address().is_none_or(|a| !a.is_empty() && a == a.trim()));
}
