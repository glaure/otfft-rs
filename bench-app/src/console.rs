//! Windows: a release `otfft-bench` is a window program (no console window), so when it is given arguments it
//! attaches to the console of the program that started it and points its standard output and error there,
//! unless they are already redirected (to a file or a pipe), which stay as they are (D78).

use std::ffi::c_void;
use std::os::windows::io::IntoRawHandle;

type Handle = *mut c_void;
const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
const STD_ERROR_HANDLE: u32 = -12i32 as u32;
const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
const INVALID_HANDLE_VALUE: isize = -1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetStdHandle(which: u32) -> Handle;
    fn SetStdHandle(which: u32, handle: Handle) -> i32;
    fn AttachConsole(process_id: u32) -> i32;
}

/// Whether the standard handle `which` is missing (a window program started from Explorer has none).
fn is_missing(which: u32) -> bool {
    // SAFETY: `GetStdHandle` takes one of the documented constants and returns a handle value (or null or
    // INVALID_HANDLE_VALUE); nothing is read or written through it.
    let h = unsafe { GetStdHandle(which) };
    h.is_null() || h as isize == INVALID_HANDLE_VALUE
}

/// Attaches to the parent's console and gives the missing standard output and error handles to it.
/// Returns whether it did; false when both are already redirected or there is no console to attach to
/// (Explorer, a service, CI without a console), in which case the program runs without output.
pub fn attach_parent_console() -> bool {
    let wanted: Vec<u32> = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().filter(|&w| is_missing(w)).collect();
    if wanted.is_empty() {
        return false;
    }
    // SAFETY: `AttachConsole` takes a process id or ATTACH_PARENT_PROCESS and fails with 0 if there is no
    // parent console; it touches no memory of ours.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return false;
    }
    let Ok(conout) = std::fs::OpenOptions::new().write(true).open("CONOUT$") else {
        return false;
    };
    // The raw handle is kept open for the rest of the process on purpose (`into_raw_handle` does not close it):
    // the standard handles point to it until the program ends.
    let raw: Handle = conout.into_raw_handle();
    for which in wanted {
        // SAFETY: `raw` is a valid, open handle to the console output that stays open (see above); `which`
        // is a documented constant.
        unsafe {
            SetStdHandle(which, raw);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_process_has_its_handles_or_attaching_is_harmless() {
        // a test run by cargo has redirected handles (nothing to do) or a console; either way the call returns
        // and does not close or replace a handle that works
        let before = (is_missing(STD_OUTPUT_HANDLE), is_missing(STD_ERROR_HANDLE));
        let attached = attach_parent_console();
        let after = (is_missing(STD_OUTPUT_HANDLE), is_missing(STD_ERROR_HANDLE));
        if before == (false, false) {
            assert!(!attached, "nothing to attach when both handles exist");
            assert_eq!(after, before);
        } else if attached {
            assert_eq!(after, (false, false), "the missing handles now point to the console");
        } else {
            assert_eq!(after, before, "no console to attach to: nothing changes");
        }
    }
}
