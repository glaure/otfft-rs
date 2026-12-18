//! The time left of a run, and the local time of day it is done at (UI-1, D99): from the system's clock
//! and time zone, without a date library. Used by the window and the command line.

use std::time::Duration;

/// The duration of the whole run, from the time that `fraction` of its work took. Nothing before some work is done.
pub fn estimate_total(elapsed: Duration, fraction: f64) -> Option<Duration> {
    (fraction > 0.0 && elapsed >= Duration::from_secs(1)).then(|| elapsed.div_f64(fraction))
}

/// The time left, and from a minute on the local time the run is done at (`now`: seconds since local
/// midnight, D99).
pub fn time_left(estimate: Option<Duration>, elapsed: Duration, now: Option<u32>) -> String {
    let Some(total) = estimate else { return "estimating the time left".to_string() };
    let left = total.saturating_sub(elapsed);
    let text = match left.as_secs() {
        0..10 => return "a few seconds left".to_string(),
        s @ 10..60 => return format!("about {} s left", s / 10 * 10),
        s => format!("about {} min left", (s + 30) / 60),
    };
    match now {
        Some(now) => format!("{text}  ·  {}", done_at(now, left)),
        None => text,
    }
}

/// Seconds since local midnight now, or `None` where the system does not tell it.
pub fn seconds_of_day() -> Option<u32> {
    os::seconds_of_day()
}

/// `done around 14:32` for a run that ends `left` after the local time `now` (seconds since midnight),
/// rounded to the minute; `tomorrow` when it ends after midnight, `in N days` after that.
pub fn done_at(now: u32, left: Duration) -> String {
    let end = u64::from(now) + left.as_secs() + 30;
    let (days, of_day) = (end / 86_400, end % 86_400);
    let hm = format!("{:02}:{:02}", of_day / 3600, of_day % 3600 / 60);
    match days {
        0 => format!("done around {hm}"),
        1 => format!("done around {hm} tomorrow"),
        d => format!("done around {hm} in {d} days"),
    }
}

#[cfg(all(unix, target_pointer_width = "64"))]
mod os {
    /// `struct tm` of glibc, musl and macOS: nine `int`s, then the offset and the zone name.
    #[repr(C)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        mday: i32,
        mon: i32,
        year: i32,
        wday: i32,
        yday: i32,
        isdst: i32,
        gmtoff: i64,
        zone: *const u8,
    }

    unsafe extern "C" {
        fn time(t: *mut i64) -> i64;
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }

    pub fn seconds_of_day() -> Option<u32> {
        let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
        // SAFETY: `time_t` is 64 bits on 64-bit Linux and macOS (the cfg); `time` with a null pointer only
        // returns the time; `localtime_r` writes one `struct tm` into `tm`, which has its layout and lives
        // for the call, and returns null on failure.
        let ok = unsafe {
            let now = time(std::ptr::null_mut());
            !localtime_r(&now, &mut tm).is_null()
        };
        (ok && (0..24).contains(&tm.hour) && (0..60).contains(&tm.min) && (0..=60).contains(&tm.sec))
            .then(|| (tm.hour * 3600 + tm.min * 60 + tm.sec.min(59)) as u32)
    }
}

#[cfg(windows)]
mod os {
    /// `SYSTEMTIME`.
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }

    pub fn seconds_of_day() -> Option<u32> {
        let mut t = SystemTime::default();
        // SAFETY: `GetLocalTime` writes one `SYSTEMTIME`, which `t` is, and cannot fail.
        unsafe { GetLocalTime(&mut t) };
        (t.hour < 24 && t.minute < 60 && t.second < 60)
            .then(|| u32::from(t.hour) * 3600 + u32::from(t.minute) * 60 + u32::from(t.second))
    }
}

#[cfg(not(any(windows, all(unix, target_pointer_width = "64"))))]
mod os {
    pub fn seconds_of_day() -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_follows_the_share_of_the_work() {
        let s = Duration::from_secs;
        assert_eq!(estimate_total(s(5), 0.0), None);
        assert_eq!(estimate_total(Duration::from_millis(200), 0.01), None);
        assert_eq!(estimate_total(s(30), 0.25), Some(s(120)));
        assert_eq!(time_left(None, s(3), None), "estimating the time left");
        assert_eq!(time_left(Some(s(120)), s(30), None), "about 2 min left");
        assert_eq!(time_left(Some(s(120)), s(75), Some(0)), "about 40 s left");
        assert_eq!(time_left(Some(s(120)), s(130), Some(0)), "a few seconds left");
        // from a minute on, with the local time of day the run is done at
        let at_14_20 = Some(14 * 3600 + 20 * 60);
        assert_eq!(time_left(Some(s(900)), s(180), at_14_20), "about 12 min left  ·  done around 14:32");
    }

    #[test]
    fn the_end_is_rounded_to_the_minute_and_may_be_tomorrow() {
        let at = |h: u32, m: u32, s: u32| h * 3600 + m * 60 + s;
        let min = |m: u64| Duration::from_secs(60 * m);
        assert_eq!(done_at(at(14, 20, 0), min(12)), "done around 14:32");
        assert_eq!(done_at(at(14, 20, 29), Duration::ZERO), "done around 14:20");
        assert_eq!(done_at(at(14, 20, 30), Duration::ZERO), "done around 14:21");
        assert_eq!(done_at(at(23, 50, 0), min(15)), "done around 00:05 tomorrow");
        assert_eq!(done_at(at(9, 0, 0), min(2 * 24 * 60)), "done around 09:00 in 2 days");
        assert_eq!(done_at(at(23, 59, 45), Duration::ZERO), "done around 00:00 tomorrow");
    }

    /// The system call runs and gives a time of day on the systems that have one.
    #[test]
    fn the_system_tells_the_time_of_day() {
        let s = seconds_of_day();
        #[cfg(any(windows, all(unix, target_pointer_width = "64")))]
        assert!(s.is_some_and(|s| s < 86_400), "{s:?}");
        let _ = s;
    }
}
