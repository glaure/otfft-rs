//! UI-19: the profile writer and reader, the privacy of the file, the check of results.

use otfft_bench_core::machine::{MachineInfo, clean_brand};
use otfft_bench_core::measure::{Samples, is_correct, measure_with, rel_error};
use otfft_bench_core::profile::{Profile, ProfileError, VERSION};
use otfft_bench_core::run::{Options, Job, Kind, Preset, complex_jobs, measure_job, run};
use std::sync::atomic::AtomicBool;

fn quick() -> Options {
    Options { sample_seconds: 0.0005, pin_and_raise: true, cpp: None, fftw: None }
}

fn small_profile() -> Profile {
    run(Preset::Quick, &complex_jobs(&[16, 64, 1000]), &quick(), &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn a_profile_round_trips_through_json() {
    let p = small_profile();
    assert_eq!(p.measurements.len(), 6, "two libraries, three lengths");
    assert!(p.measurements.iter().all(|m| m.correct && m.samples_ns.len() == 7 && m.median_ns.is_some()));
    let back = Profile::from_json(&p.to_json()).unwrap();
    assert_eq!(back, p);
}

#[test]
fn unknown_keys_are_ignored() {
    let mut v: serde_json::Value = serde_json::from_str(&small_profile().to_json()).unwrap();
    v["future_key"] = serde_json::json!({"a": 1});
    v["machine"]["future_cache_sizes"] = serde_json::json!([32768]);
    v["measurements"][0]["future"] = serde_json::json!(true);
    assert!(Profile::from_json(&v.to_string()).is_ok());
}

#[test]
fn another_version_or_format_is_refused_with_its_name() {
    let mut v: serde_json::Value = serde_json::from_str(&small_profile().to_json()).unwrap();
    v["version"] = serde_json::json!(2);
    assert_eq!(Profile::from_json(&v.to_string()).unwrap_err(), ProfileError::WrongVersion(2));
    assert!(Profile::from_json(&v.to_string()).unwrap_err().to_string().contains('2'));
    v["version"] = serde_json::json!(VERSION);
    v["format"] = serde_json::json!("something-else");
    assert_eq!(Profile::from_json(&v.to_string()).unwrap_err(), ProfileError::WrongFormat("something-else".into()));
    assert!(matches!(Profile::from_json("not json"), Err(ProfileError::Invalid(_))));
    assert!(matches!(Profile::from_json("{}"), Err(ProfileError::WrongFormat(_))));
}

#[test]
fn the_file_has_no_user_or_host_name_and_no_path() {
    let text = small_profile().to_json();
    for var in ["USERNAME", "USER", "LOGNAME", "COMPUTERNAME", "HOSTNAME", "USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(var) {
            // short values (a user called "a") would match by accident
            if value.len() >= 4 {
                assert!(!text.contains(&value), "the profile contains {var} = {value}");
            }
        }
    }
    let cwd = std::env::current_dir().unwrap();
    assert!(!text.contains(&cwd.to_string_lossy().replace('\\', "\\\\")), "the profile contains the working folder");
}

#[test]
fn the_machine_summary_is_filled() {
    let m = MachineInfo::detect();
    assert!(m.logical_cpus >= 1);
    assert!(!m.os.is_empty() && !m.arch.is_empty() && !m.cpu_brand.is_empty());
    assert!(m.available_isas.contains(&m.detected_isa), "the detected set is available");
    assert!(m.available_isas.contains(&"scalar".to_string()));
    assert_eq!(clean_brand("  Intel(R)   Core(TM)  i7 "), "Intel(R) Core(TM) i7");
}

/// UI-9: what the system gives on the systems of CI and here; checked for being consistent, not for a CPU.
#[test]
fn the_machine_summary_has_the_cores_caches_memory_and_system() {
    let m = MachineInfo::detect();
    if cfg!(any(target_os = "linux", windows, target_os = "macos")) {
        let p = m.physical_cores.expect("physical cores");
        assert!(p >= 1 && p <= m.logical_cpus.max(p), "{p} cores, {} logical", m.logical_cpus);
        assert!(m.memory_bytes.expect("memory") >= 256 << 20);
        assert!(m.os_version.as_deref().is_some_and(|v| !v.is_empty()));
        assert!(m.caches.iter().any(|c| c.level == 1), "an L1 cache: {:?}", m.caches);
        assert!(m.caches.iter().all(|c| c.size_bytes >= 1024 && (1..=4).contains(&c.level)));
    }
    if cfg!(target_arch = "x86_64") {
        assert!(m.cpu_vendor.as_deref().is_some_and(|v| v.len() == 12), "{:?}", m.cpu_vendor);
        assert!(m.cpu_family.is_some() && m.cpu_model.is_some() && m.cpu_stepping.is_some());
    }
    let labels: Vec<&str> = m.details().iter().map(|d| d.0).collect();
    for l in ["CPU", "Cores", "System", "Instruction sets", "Flags"] {
        assert!(labels.contains(&l), "{l} in {labels:?}");
    }
    assert_eq!(otfft_bench_core::machine::binary_size(32 << 10), "32 KiB");
    assert_eq!(otfft_bench_core::machine::binary_size(31_729_636 * 1024), "30.3 GiB");
}

/// UI-10: a file written before the keys of UI-9 were added still reads.
#[test]
fn a_profile_without_the_newer_machine_keys_still_reads() {
    let p = small_profile();
    let mut v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
    let machine = v["machine"].as_object_mut().unwrap();
    for key in ["cpu_vendor", "cpu_family", "cpu_model", "cpu_stepping", "midr", "physical_cores", "caches", "memory_bytes", "os_version", "emulation"] {
        machine.remove(key);
    }
    let old = Profile::from_json(&v.to_string()).expect("an older file reads");
    assert_eq!(old.machine.cpu_brand, p.machine.cpu_brand);
    assert!(old.machine.caches.is_empty() && old.machine.physical_cores.is_none());
}

#[test]
fn a_wrong_result_is_not_correct_and_a_right_one_is() {
    let a = [(1.0, 2.0), (3.0, -4.0)];
    let mut b = a;
    assert!(is_correct(rel_error(a.iter().copied(), b.iter().copied())));
    b[1].0 += 1e-3;
    assert!(!is_correct(rel_error(a.iter().copied(), b.iter().copied())));
    assert!(!is_correct(f64::NAN));
}

#[test]
fn measure_gives_seven_sorted_samples_and_flags_noise() {
    let mut x = 0u64;
    let s = measure_with(|refill| if !refill { x = std::hint::black_box(x + 1) }, 0.0005);
    assert_eq!(s.ns.len(), 7);
    assert!(s.ns.windows(2).all(|w| w[0] <= w[1]));
    assert!(s.median() > 0.0);
    let quiet = Samples { ns: vec![100.0, 101.0, 102.0, 103.0, 104.0, 105.0, 106.0] };
    let one_outlier = Samples { ns: vec![100.0, 101.0, 102.0, 103.0, 104.0, 105.0, 150.0] };
    let broad = Samples { ns: vec![100.0, 105.0, 110.0, 118.0, 125.0, 131.0, 140.0] };
    assert!(!quiet.is_noisy());
    assert!(one_outlier.spread() > 0.4 && !one_outlier.is_noisy(), "one outlier does not make a run noisy");
    assert!(broad.is_noisy(), "samples that differ by more than 10% in the middle do");
}

#[test]
fn a_cancelled_run_keeps_what_it_has() {
    let cancel = AtomicBool::new(false);
    let mut seen = 0;
    let p = run(Preset::Quick, &complex_jobs(&[16, 64, 256]), &quick(), &cancel, &mut |_| {
        seen += 1;
        if seen == 2 {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    assert_eq!(p.measurements.len(), 2, "the first length is kept, the second stops before it measures");
    assert!(p.measurements.iter().all(|m| m.length == 16 && m.correct));
}

fn rows(jobs: &[Job], classes: bool) -> Vec<otfft_bench_core::profile::Measurement> {
    jobs.iter().flat_map(|&j| measure_job(j, classes, 0.0005, &Default::default())).collect()
}

#[test]
fn a_complex_job_times_new_every_class_and_rustfft() {
    let m = rows(&[Job { kind: Kind::Complex, length: 256 }], true);
    assert!(m.iter().all(|r| r.correct && r.kind == "complex" && r.samples_ns.len() == 7));
    let classes: Vec<&str> = m.iter().filter_map(|r| r.class.as_deref()).collect();
    for c in ["Dif4", "Dif8", "Dif16", "Dit4", "Dit8", "Dit16"] {
        assert!(classes.contains(&c), "{c} missing in {classes:?}");
    }
    assert_eq!(m.iter().filter(|r| r.library == "otfft-rs" && r.class.is_none()).count(), 1, "one `new` row");
    assert_eq!(m.iter().filter(|r| r.library == "rustfft").count(), 1);
    // every class runs on the instruction set that detect() returns
    let isa = otfft_rs::isa_name(otfft_rs::Isa::detect());
    assert!(m.iter().filter(|r| r.class.is_some()).all(|r| r.isa.as_deref() == Some(isa)));
}

#[test]
fn smooth_and_prime_lengths_have_no_classes_and_are_right() {
    let m = rows(&[Job { kind: Kind::Complex, length: 60 }, Job { kind: Kind::Complex, length: 101 }], true);
    assert_eq!(m.len(), 4, "new and rustfft at each length");
    assert!(m.iter().all(|r| r.correct && r.class.is_none()));
}

#[test]
fn a_real_job_checks_against_realfft_and_times_the_classes() {
    let m = rows(&[Job { kind: Kind::Real, length: 128 }, Job { kind: Kind::Real, length: 24 }], true);
    assert!(m.iter().all(|r| r.correct && r.kind == "real"));
    assert!(m.iter().any(|r| r.length == 128 && r.class.is_some()));
    assert!(m.iter().all(|r| r.length != 24 || r.class.is_none()), "no classes for 24");
    assert!(m.iter().any(|r| r.library == "realfft" && r.length == 24));
}

#[test]
fn without_classes_a_job_has_only_new_and_the_other_library() {
    let m = rows(&[Job { kind: Kind::Complex, length: 256 }, Job { kind: Kind::Real, length: 256 }], false);
    assert_eq!(m.len(), 4);
    assert!(m.iter().all(|r| r.class.is_none()));
}

#[test]
fn the_standard_preset_has_the_lengths_of_the_spec() {
    let jobs = Preset::Standard.jobs();
    let has = |k: Kind, n: usize| jobs.contains(&Job { kind: k, length: n });
    for k in 4..=22 {
        assert!(has(Kind::Complex, 1 << k) && has(Kind::Real, 1 << k), "2^{k}");
    }
    assert!(has(Kind::Complex, 1_000_000) && has(Kind::Complex, 100_003) && has(Kind::Real, 20_014));
    assert!(jobs.iter().filter(|j| j.kind == Kind::Real).all(|j| j.length % 2 == 0), "real lengths are even");
    assert!(Preset::Standard.classes() && !Preset::Quick.classes());
    assert_eq!(Preset::from_name("standard"), Some(Preset::Standard));
    assert_eq!(Preset::Quick.jobs().len(), 9);
}

#[test]
fn the_profile_records_the_pinning_and_old_files_without_it_are_read() {
    let on = run(Preset::Quick, &complex_jobs(&[16]), &quick(), &AtomicBool::new(false), &mut |_| {});
    assert!(on.settings.pin_and_raise);
    #[cfg(any(windows, target_os = "linux"))]
    assert!(on.settings.pinned_cpu.is_some());
    let off = Options { pin_and_raise: false, ..quick() };
    let p = run(Preset::Quick, &complex_jobs(&[16]), &off, &AtomicBool::new(false), &mut |_| {});
    assert!(!p.settings.pin_and_raise && p.settings.pinned_cpu.is_none() && !p.settings.priority_raised);
    // a file made before the keys existed
    let mut v: serde_json::Value = serde_json::from_str(&on.to_json()).unwrap();
    assert!(on.settings.power.allowed_cpus.is_some_and(|a| a >= 1), "{:?}", on.settings.power);
    assert!(on.settings.power.source.is_some() || !cfg!(target_os = "linux"), "Linux always gives a power source");
    assert_eq!(on.settings.cpp_backend, None, "no C++ library in the run");
    for k in ["pin_and_raise", "pinned_cpu", "priority_raised", "power", "cpp_backend"] {
        v["settings"].as_object_mut().unwrap().remove(k);
    }
    let old = Profile::from_json(&v.to_string()).unwrap();
    assert!(!old.settings.pin_and_raise && old.settings.pinned_cpu.is_none());
    assert_eq!(old.settings.power, otfft_bench_core::power::Power::default());
}

/// UI-1: the rows arrive job by job, and together they are the profile.
#[test]
fn a_live_run_hands_out_the_rows_of_each_job() {
    use otfft_bench_core::run::{Event, run_live};
    let mut batches = Vec::new();
    let mut fractions = Vec::new();
    let p = run_live(Preset::Quick, &complex_jobs(&[16, 64, 256]), &quick(), &AtomicBool::new(false), &mut |e| match e {
        Event::Started(s) => fractions.push(s.fraction),
        Event::Measured(rows) => batches.push(rows.to_vec()),
    });
    assert_eq!(batches.len(), 3);
    assert_eq!(batches.concat(), p.measurements);
    assert_eq!(fractions[0], 0.0);
    assert!(fractions.windows(2).all(|w| w[0] < w[1]) && fractions[2] < 1.0);
}

/// UI-1: a cancel does not wait for the end of the length; with samples this long that would take seconds.
#[test]
fn a_cancel_stops_inside_a_job() {
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        c.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let options = otfft_bench_core::run::Options { sample_seconds: 0.25, pin_and_raise: false, ..Default::default() };
    let t0 = std::time::Instant::now();
    let p = run(Preset::Quick, &complex_jobs(&[64]), &options, &cancel, &mut |_| {});
    t.join().unwrap();
    assert!(t0.elapsed() < std::time::Duration::from_millis(1600), "{:?}", t0.elapsed());
    assert!(p.measurements.is_empty(), "an interrupted measurement is no row, and not a wrong result");
}

/// UI-1: a long length is a larger part of the run than a short one.
#[test]
fn a_job_weighs_more_when_it_is_longer() {
    use otfft_bench_core::run::job_weight;
    let scope = Preset::Standard.scope(4);
    let w = |n| job_weight(complex_jobs(&[n])[0], &scope);
    assert!(w(1 << 22) > 20.0 * w(1 << 10));
}

/// UI-5: the noisy rows are measured again and only they are replaced.
#[test]
fn noisy_rows_are_measured_again_and_only_they_are_replaced() {
    use otfft_bench_core::run::{noisy_jobs, replace_noisy};
    let jobs = complex_jobs(&[16, 64, 256]);
    let mut p = run(Preset::Quick, &jobs, &quick(), &AtomicBool::new(false), &mut |_| {});
    for m in &mut p.measurements {
        m.noisy = false;
    }
    // the otfft-rs row at 64 and both rows at 256 are noisy
    for m in p.measurements.iter_mut().filter(|m| (m.length == 64 && m.library == "otfft-rs") || m.length == 256) {
        m.noisy = true;
        m.samples_ns = vec![1.0; 7];
    }
    let before = p.clone();
    let again = noisy_jobs(&p);
    assert_eq!(again.iter().map(|j| j.length).collect::<Vec<_>>(), [64, 256]);
    let fresh = run(Preset::Quick, &again, &quick(), &AtomicBool::new(false), &mut |_| {});
    assert_eq!(replace_noisy(&mut p, &fresh.measurements), 3, "the rustfft row at 64 was not noisy");
    for (old, now) in before.measurements.iter().zip(&p.measurements) {
        if old.noisy {
            assert_ne!(old.samples_ns, now.samples_ns, "{} {} was measured again", old.library, old.length);
        } else {
            assert_eq!(old, now, "a row that was not noisy is kept");
        }
    }
}

/// UI-6: the CSV has the columns of `four_way` first and one line per measurement; a wrong result has no median.
#[test]
fn the_csv_has_the_columns_of_four_way_and_every_row() {
    use otfft_bench_core::csv::{HEADER, to_csv};
    let mut p = small_profile();
    p.measurements[1].correct = false;
    p.measurements[1].median_ns = None;
    let text = to_csv(&p);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], HEADER);
    assert!(HEADER.starts_with("library,kind,category,n,median_ns,"), "the columns of four_way come first");
    assert_eq!(lines.len(), 1 + p.measurements.len());
    for (line, m) in lines[1..].iter().zip(&p.measurements) {
        let f: Vec<&str> = line.split(',').collect();
        assert_eq!(f.len(), 10, "{line}");
        assert_eq!((f[0], f[1], f[3]), (m.library.as_str(), m.kind.as_str(), m.length.to_string().as_str()));
        assert_eq!(f[2], if m.length == 1000 { "smooth" } else { "pow2" });
        match m.median_ns.filter(|_| m.correct) {
            Some(t) => assert!((f[4].parse::<f64>().unwrap() - t).abs() <= 0.05 + 1e-9, "{} against {t}", f[4]),
            None => assert_eq!(f[4], "", "a wrong result has no time"),
        }
        assert_eq!(f[8], m.correct.to_string());
    }
}
