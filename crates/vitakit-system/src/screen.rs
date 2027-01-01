//! Keeps the screen of the Vita on.

use vitasdk_sys::*;

/// The Vita turns its screen off and goes to sleep when the user does nothing for a while. This
/// starts that time again, so an app that the user only watches has to call it every few seconds.
pub fn keep_screen_on() {
    unsafe { sceKernelPowerTick(SCE_KERNEL_POWER_TICK_DEFAULT) };
}
