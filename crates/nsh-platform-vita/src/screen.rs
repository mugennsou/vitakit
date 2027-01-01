//! Keeps the screen on while the app shows something that the user only watches.

use std::sync::atomic;

use nsh_core::element;

/// How many components that are shown at the moment want it.
static COMPONENT_COUNT: atomic::AtomicU32 = atomic::AtomicU32::new(0);

/// Keeps the Vita from turning its screen off and going to sleep while the user presses nothing. Call
/// it in a component. It ends by itself when that component is gone, such as when its page closes.
pub fn keep_screen_on() {
    COMPONENT_COUNT.fetch_add(1, atomic::Ordering::Relaxed);

    element::cleanup(|| {
        COMPONENT_COUNT.fetch_sub(1, atomic::Ordering::Relaxed);
    });
}

/// Has to be called all the time, as the system starts to wait again after each call.
pub fn update() {
    if COMPONENT_COUNT.load(atomic::Ordering::Relaxed) > 0 {
        vitakit_system::keep_screen_on();
    }
}
