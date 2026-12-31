//! Writes a message as lines with the time, the level and the source.

use std::mem;

use vitasdk_sys::*;

/// Each line of a longer message gets the same start, so every line of the log looks alike.
pub fn format_lines(level: log::Level, source: &str, message: &str) -> String {
    let time = local_time();

    message
        .lines()
        .map(|line| format!("{time} {level:<5} {source}  {line}\n"))
        .collect()
}

/// The time that the Vita shows to its user.
fn local_time() -> String {
    let mut now: SceDateTime = unsafe { mem::zeroed() };
    unsafe { sceRtcGetCurrentClockLocalTime(&mut now) };

    format!(
        "{:02}:{:02}:{:02}.{:03}",
        now.hour,
        now.minute,
        now.second,
        now.microsecond / 1000
    )
}
