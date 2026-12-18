//! UI-12: the file name, the issue title and the link to a new issue of a profile.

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
fn the_title_names_cpu_system_and_version() {
    let s = issue_title(&profile());
    assert!(s.starts_with("otfft-rs profile: Intel(R) Core(TM) Ultra 7 268V, "), "{s}");
    assert!(s.ends_with(", otfft-rs 0.0.1"), "{s}");
}

#[test]
fn the_issue_link_opens_the_profile_form_with_the_encoded_title_only() {
    let p = profile();
    let url = issue_url(&issue_title(&p));
    assert_eq!(
        url.split_once("&title=").unwrap().0,
        "https://github.com/glaure/otfft-rs/issues/new?template=profile.yml"
    );
    assert!(url.contains("&title=otfft-rs%20profile%3A%20Intel%28R%29"), "{url}");
    assert!(!url.contains(' ') && !url.contains('(') && url.matches('&').count() == 1, "{url}");
    assert!(!url.contains("avx") && !url.contains("measurements"), "nothing but the title from the profile: {url}");
    assert_eq!(percent_encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
}

/// The form the link names exists, labels the issue `profile` and asks for the file.
#[test]
fn the_profile_form_is_in_the_repository() {
    let path = format!("{}/../.github/ISSUE_TEMPLATE/{PROFILE_FORM}", env!("CARGO_MANIFEST_DIR"));
    let form = std::fs::read_to_string(&path).expect("the issue form");
    assert!(form.contains("labels: [\"profile\"]"), "{form}");
    assert!(form.contains("title: \"otfft-rs profile: \""), "{form}");
    assert!(form.contains("id: profile") && form.contains("required: true"), "{form}");
}

#[test]
fn dates_come_out_right() {
    assert_eq!(date_from_days(0), "1970-01-01");
    assert_eq!(date_from_days(20_439), "2025-12-17");
    assert_eq!(date_from_days(11_016), "2000-02-29");
    assert_eq!(today().len(), 10);
}
