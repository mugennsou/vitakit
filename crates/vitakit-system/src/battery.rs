//! Reads the battery of the Vita.

use anyhow::Context as _;
use vitasdk_sys::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// How full it is, from 0 to 100.
    pub percent: u32,
    pub is_charging: bool,
}

pub fn read_battery() -> anyhow::Result<Battery> {
    let percent = unsafe { scePowerGetBatteryLifePercent() };
    let percent = u32::try_from(percent)
        .with_context(|| format!("scePowerGetBatteryLifePercent failed: {percent:#010x}"))?;

    Ok(Battery {
        percent,
        is_charging: unsafe { scePowerIsBatteryCharging() } != 0,
    })
}
