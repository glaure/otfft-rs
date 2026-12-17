//! Naming and sending a profile (UI-12, D68): the file name, the e-mail subject and the `mailto:` link.
//! The app never uploads; the user attaches the file in their mail program.

use crate::profile::Profile;

/// The profile address, set when the app is built (`OTFFT_BENCH_PROFILE_ADDRESS`); `None` until it is
/// chosen, and when the variable is empty (the release workflow sets it from a repository variable).
pub fn profile_address() -> Option<&'static str> {
    option_env!("OTFFT_BENCH_PROFILE_ADDRESS").map(str::trim).filter(|a| !a.is_empty())
}

/// Letters, digits, `-` and `.` kept; every other run of characters becomes one `-`.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// `otfft-profile-<cpu>-<date>.json` (UI-10). `date` is `YYYY-MM-DD`.
pub fn file_name(profile: &Profile, date: &str) -> String {
    format!("otfft-profile-{}-{}.json", slug(&profile.machine.cpu_brand), slug(date))
}

/// `otfft-rs profile: <CPU brand>, <os> <arch>, otfft-rs <version>` (UI-12).
pub fn mail_subject(profile: &Profile) -> String {
    format!(
        "otfft-rs profile: {}, {} {}, otfft-rs {}",
        profile.machine.cpu_brand, profile.machine.os, profile.machine.arch, profile.software.otfft_rs_version
    )
}

/// The body: one line asking to attach the file, nothing from the profile (UI-12).
pub fn mail_body(file_name: &str) -> String {
    format!("Please attach the profile file {file_name} to this message before sending it.")
}

/// Percent-encodes everything but the unreserved characters of RFC 3986.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `mailto:<address>?subject=...&body=...`.
pub fn mailto(address: &str, subject: &str, body: &str) -> String {
    format!("mailto:{address}?subject={}&body={}", percent_encode(subject), percent_encode(body))
}

/// Today's date as `YYYY-MM-DD` (UTC), from the system clock.
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    date_from_days((secs / 86_400) as i64)
}

/// Days since 1970-01-01 to `YYYY-MM-DD` (the civil-from-days algorithm of H. Hinnant).
pub fn date_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", y + i64::from(m <= 2), m, d)
}
