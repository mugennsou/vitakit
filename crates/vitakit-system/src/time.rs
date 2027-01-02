//! Reads the clock of the Vita. The standard library only knows the time in UTC.

use std::mem;

use vitasdk_sys::*;

/// A date and a time, as the clock of the Vita shows them to its user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    /// From 1 to 12.
    pub month: u16,
    pub day: u16,
    /// From 0 to 23. [`uses_24_hour_clock`](crate::uses_24_hour_clock) tells how to show it.
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// The time now, in the time zone that the user chose for this Vita.
pub fn read_local_time() -> anyhow::Result<LocalTime> {
    let mut now: SceDateTime = unsafe { mem::zeroed() };
    let result = unsafe { sceRtcGetCurrentClockLocalTime(&mut now) };
    anyhow::ensure!(
        result >= 0,
        "sceRtcGetCurrentClockLocalTime failed: {result:#010x}"
    );

    Ok(LocalTime {
        year: now.year,
        month: now.month,
        day: now.day,
        hour: now.hour,
        minute: now.minute,
        second: now.second,
    })
}
