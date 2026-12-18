//! A tuning table from a profile (UI-13): the fastest class per instruction set and power-of-two
//! length, in the format of the library's tuning file (TUN-1).

use crate::profile::{Measurement, Profile};
use otfft_rs::{isa_from_name, kernel_name};
pub use otfft_rs::{Isa, Kernel, Tuning};
use std::collections::BTreeMap;

/// The classes timed for one instruction set and length: the set's name, and each class with its
/// median and whether it was noisy.
type Group = (String, Vec<(Kernel, f64, bool)>);

/// A runner-up this close to the fastest class is named in the comments, as `ffttune` does (TUN-5).
pub const TIE: f64 = 0.05;

/// The table of a profile and the comment lines that go above it.
#[derive(Debug)]
pub struct FromProfile {
    pub tuning: Tuning,
    pub comments: Vec<String>,
}

impl FromProfile {
    /// The text of the tuning file: `otfft-tuning 1`, the comments, the entries.
    pub fn text(&self) -> String {
        self.tuning.to_text(&self.comments)
    }
}

/// The rows a table is made of: complex, otfft-rs, one thread, a named class, a power of two.
fn class_rows(p: &Profile) -> impl Iterator<Item = &Measurement> {
    p.measurements.iter().filter(|m| {
        m.kind == "complex" && m.library == "otfft-rs" && m.threads == 1 && m.class.is_some() && m.length.is_power_of_two()
    })
}

fn row_name(m: &Measurement) -> String {
    format!(
        "complex 2^{} {} {}",
        m.length.trailing_zeros(),
        m.isa.as_deref().unwrap_or("(no instruction set)"),
        m.class.as_deref().unwrap_or("")
    )
}

/// The fastest class per instruction set and length of the profile's class rows. Refused, with every
/// reason, when such a row is wrong or names an instruction set or class this library does not know,
/// when a noisy row could change the winner (it is the fastest or within `TIE` of it), and when the
/// profile has no class rows at all. A noisy row slower than that is named in the comments only.
pub fn from_profile(p: &Profile) -> Result<FromProfile, Vec<String>> {
    let mut problems = Vec::new();
    // (position of the instruction set in Isa::ALL, log2 N) -> the group
    let mut groups: BTreeMap<(usize, u32), Group> = BTreeMap::new();
    for m in class_rows(p) {
        let isa = m.isa.as_deref().and_then(isa_from_name);
        let kernel = m.class.as_deref().and_then(|c| Kernel::ALL.iter().copied().find(|&k| kernel_name(k) == c));
        let (Some(isa), Some(kernel)) = (isa, kernel) else {
            problems.push(format!("{}: unknown instruction set or class", row_name(m)));
            continue;
        };
        let median = match (m.correct, m.median_ns) {
            (true, Some(t)) => t,
            _ => {
                problems.push(format!("{}: wrong result", row_name(m)));
                continue;
            }
        };
        let at = Isa::ALL.iter().position(|&i| i == isa).unwrap_or(usize::MAX);
        let name = m.isa.clone().unwrap_or_default();
        groups.entry((at, m.length.trailing_zeros())).or_insert((name, Vec::new())).1.push((kernel, median, m.noisy));
    }
    if groups.is_empty() && problems.is_empty() {
        problems.push(
            "the profile has no timings of the single classes: they are in the Standard and Profile presets, \
             and in a custom run with every class"
                .to_string(),
        );
    }

    let mut tuning = Tuning::new();
    let mut ties = Vec::new();
    let mut slow_noisy = Vec::new();
    for (&(_, log2n), (isa_text, classes)) in &mut groups {
        classes.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (best, t, _) = classes[0];
        for &(k, median, _) in classes.iter().filter(|c| c.2) {
            if median <= t * (1.0 + TIE) {
                problems.push(format!(
                    "complex 2^{log2n} {isa_text} {}: noisy (the samples differ by more than 10%), and it is {}",
                    kernel_name(k),
                    if k == best { "the fastest class".to_string() } else { format!("within 5% of the fastest ({})", kernel_name(best)) }
                ));
            } else {
                slow_noisy.push(format!("{isa_text} {log2n} {}", kernel_name(k)));
            }
        }
        tuning.set(isa_from_name(isa_text).expect("checked above"), log2n, best);
        let close: Vec<String> = classes[1..]
            .iter()
            .filter(|c| c.1 <= t * (1.0 + TIE))
            .map(|c| format!("{} +{:.1}%", kernel_name(c.0), (c.1 / t - 1.0) * 100.0))
            .collect();
        if !close.is_empty() {
            ties.push(format!("{isa_text} {log2n} {}: within 5%: {}", kernel_name(best), close.join(", ")));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }

    let m = &p.machine;
    let mut comments = vec![format!("from a profile of otfft-bench (UI-13): {}", m.cpu_brand)];
    comments.extend(m.details().into_iter().filter(|d| matches!(d.0, "Identity" | "System" | "Emulation")).map(|(l, t)| format!("{l}: {t}")));
    let s = &p.software;
    comments.push(format!(
        "measured by otfft-bench {} with otfft-rs {} ({}), {}, {}; preset {}",
        s.app_version, s.otfft_rs_version, s.git_commit, s.rustc, s.target, p.settings.preset
    ));
    comments.push("the class with the smallest median, complex, one thread".to_string());
    if !slow_noisy.is_empty() {
        comments.push(format!("noisy, but more than 5% slower than the fastest: {}", slow_noisy.join(", ")));
    }
    comments.extend(ties);
    Ok(FromProfile { tuning, comments })
}
